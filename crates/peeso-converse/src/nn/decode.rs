//! Decoding. Test mode is deterministic: greedy (`beam = 1`) or beam search; sampling at a
//! low temperature is optional and seeded. Each step mixes the word distribution with the
//! copy distribution over the frame's tokens, so a frame word outside the vocabulary can
//! still be said.

use std::time::Instant;

use candle_core::{Result, Tensor};

use super::model::{Encoded, Network};
use crate::check::complete;
use crate::required::Group;
use super::vocab::{BOS, EOS, UNK, Vocab};
use crate::phrasing::Rng;

#[derive(Clone, Copy, Debug)]
pub struct Options {
    pub beam: usize,
    pub max_len: usize,
    /// 0 for deterministic decoding; otherwise sample (one candidate) at this temperature.
    pub temperature: f32,
    pub seed: u64,
    /// Stop (with no candidate) once this time has passed.
    pub deadline: Option<Instant>,
}

impl Default for Options {
    fn default() -> Self {
        Self { beam: 3, max_len: 60, temperature: 0.0, seed: 1, deadline: None }
    }
}

#[derive(Clone)]
struct Hyp {
    words: Vec<String>,
    prev: u32,
    /// Row of the batch's state tensor.
    row: usize,
    logp: f32,
}

/// The best few sentences (as tokens) for the frame tokens `src`, best first. A candidate
/// may end only once it contains every group of `required` (see [`crate::required`]); one
/// that reaches `max_len` without them is dropped, so the result can be empty. The live
/// candidates are stepped together as one batch.
pub fn decode(m: &Network, v: &Vocab, src: &[String], required: &[Group], o: Options) -> Result<Vec<Vec<String>>> {
    let dev = m.emb.embeddings().device().clone();
    let ids: Vec<u32> = src.iter().map(|w| v.id(w)).collect();
    let n = ids.len();
    let enc1 = m.encode(&Tensor::from_vec(ids.clone(), (1, n), &dev)?, &Tensor::ones((1, n), candle_core::DType::F32, &dev)?)?;
    // Extended ids: the vocabulary, then each distinct out-of-vocabulary frame word.
    let mut extra: Vec<String> = Vec::new();
    let pos: Vec<usize> = src
        .iter()
        .zip(&ids)
        .map(|(w, &id)| {
            // Tags are never copied (a tag the vocabulary lacks would otherwise be said).
            if w.starts_with('<') {
                return UNK as usize;
            }
            if id != UNK {
                return id as usize;
            }
            let k = extra.iter().position(|e| e == w).unwrap_or_else(|| {
                extra.push(w.clone());
                extra.len() - 1
            });
            v.len() + k
        })
        .collect();
    let word = |i: usize| if i < v.len() { v.words[i].clone() } else { extra[i - v.len()].clone() };
    // Frame tags (`<subj>`, `<rel=IsA>`…) are input only, never said.
    let tags: Vec<usize> = v.words.iter().enumerate().filter(|(i, w)| w.starts_with('<') && *i != EOS as usize).map(|(i, _)| i).collect();
    let mut rng = Rng::new(o.seed);
    let width = if o.temperature > 0.0 { 1 } else { o.beam.max(1) };
    let mut live = vec![Hyp { words: vec![], prev: BOS, row: 0, logp: 0.0 }];
    let mut h = enc1.h0.clone();
    let mut done: Vec<(f32, Vec<String>)> = Vec::new();
    let mut batched: Option<(usize, Encoded)> = None;
    for _ in 0..o.max_len {
        if o.deadline.is_some_and(|d| Instant::now() >= d) {
            return Ok(Vec::new());
        }
        let k = live.len();
        if batched.as_ref().is_none_or(|(bk, _)| *bk != k) {
            batched = Some((k, enc1.repeat(k)?));
        }
        let enc = &batched.as_ref().expect("set above").1;
        let rows: Vec<u32> = live.iter().map(|hy| hy.row as u32).collect();
        let hk = h.index_select(&Tensor::new(rows.as_slice(), &dev)?, 0)?;
        let prev: Vec<u32> = live.iter().map(|hy| hy.prev).collect();
        let s = m.step(enc, &Tensor::new(prev.as_slice(), &dev)?, &hk)?;
        let gens = s.switch.flatten_all()?.to_vec1::<f32>()?;
        let vocab = s.vocab.to_vec2::<f32>()?;
        let attn = s.attn.to_vec2::<f32>()?;
        let mut next: Vec<(f32, usize, usize)> = Vec::new();
        for (hi, hy) in live.iter().enumerate() {
            let g = gens[hi];
            let mut p: Vec<f32> = vocab[hi].iter().map(|x| g * x).collect();
            p.resize(v.len() + extra.len(), 0.0);
            for (a, &q) in attn[hi].iter().zip(&pos) {
                p[q] += (1.0 - g) * a;
            }
            for &t in tags.iter().chain([&(UNK as usize)]) {
                p[t] = 0.0;
            }
            if !complete(&hy.words, required) {
                p[EOS as usize] = 0.0;
            }
            let picks: Vec<usize> = if o.temperature > 0.0 { vec![sample(&p, o.temperature, &mut rng)] } else { top(&p, width) };
            for w in picks {
                next.push((hy.logp + p[w].max(1e-12).ln(), hi, w));
            }
        }
        next.sort_by(|a, b| b.0.total_cmp(&a.0));
        let mut kept = Vec::new();
        for (lp, hi, w) in next {
            if kept.len() >= width {
                break;
            }
            let mut words = live[hi].words.clone();
            if w == EOS as usize {
                done.push((lp / (words.len() + 1) as f32, words));
                continue;
            }
            words.push(word(w));
            let prev = if w < v.len() { w as u32 } else { UNK };
            kept.push(Hyp { words, prev, row: hi, logp: lp });
        }
        if kept.is_empty() || done.len() >= width {
            break;
        }
        h = s.h;
        live = kept;
    }
    done.sort_by(|a, b| b.0.total_cmp(&a.0));
    Ok(done.into_iter().map(|(_, w)| w).take(width).collect())
}

fn top(p: &[f32], k: usize) -> Vec<usize> {
    let mut idx: Vec<usize> = (0..p.len()).collect();
    idx.sort_by(|&a, &b| p[b].total_cmp(&p[a]).then(a.cmp(&b)));
    idx.truncate(k);
    idx
}

fn sample(p: &[f32], t: f32, rng: &mut Rng) -> usize {
    let w: Vec<f64> = p.iter().map(|&x| (x.max(0.0) as f64).powf(1.0 / t as f64)).collect();
    let total: f64 = w.iter().sum();
    let mut r = (rng.step() >> 11) as f64 / (1u64 << 53) as f64 * total;
    for (i, x) in w.iter().enumerate() {
        r -= x;
        if r <= 0.0 {
            return i;
        }
    }
    top(p, 1)[0]
}

/// How to write the frame's names after decoding (lower-case → written form): the frame's own
/// spelling when it has capitals, else the name table's written form (the whole name, or
/// each word's own capital), else, for a name of two or more words that are all words writers capitalise (`words`, from
/// [`super::vocab::casing`]), each word so. Only the frame's names are recased.
pub fn names(frame: &crate::Frame, table: &crate::names::NameTable, words: &[(String, String)]) -> Vec<(String, String)> {
    let word = |w: &str| words.binary_search_by(|(k, _)| k.as_str().cmp(w)).ok().map(|i| words[i].1.clone());
    frame
        .concepts()
        .iter()
        .filter_map(|c| {
            let low = c.to_lowercase();
            // A Wikipedia title capitalises its first letter whatever the word: "Deterministic
            // algorithm" says nothing, "Marie Claire Tchecola" and "Sentosa" do.
            let title_only = low.contains(' ') && c.chars().skip(1).collect::<String>() == low.chars().skip(1).collect::<String>();
            if *c != low && !title_only {
                return Some((low, c.to_string()));
            }
            let shown = table.shown(&low);
            if shown != low {
                return Some((low, shown));
            }
            // Single words are left alone: "diamond" and "apple" are capitalised in many
            // Wikipedia sentences but are mostly common nouns.
            if !low.contains(' ') {
                return None;
            }
            let shown: Option<Vec<String>> = low.split(' ').map(word).collect();
            shown.map(|w| (low, w.join(" ")))
        })
        .collect()
}
