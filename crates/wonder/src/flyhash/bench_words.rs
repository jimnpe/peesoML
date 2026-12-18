//! Part A dev set: seeded misspellings and inflections of vocabulary words, plus made-up
//! strangers. Each candidate generator (old trigram postings, FlyHash setups) feeds the same
//! scorer; the reference is the scorer run over the whole vocabulary (no shortlist).
//!
//! Settings are chosen here, never on the 20-paragraph check, the anti-cheat pool or
//! EVAL_QUESTIONS.md.

use std::collections::HashSet;
use std::fmt::Write as _;
use std::time::Instant;

use codec_lang::encode_trigrams;
use hdc_math::HyperVector10k;

use super::config::FlyFile;
use super::words::FlyWords;
use crate::encode::vocab::{FuzzyVocab, fuzzy_compatible};

fn mix(z: u64) -> u64 {
    let z = z.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    let z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

const LETTERS: &[u8] = b"abcdefghijklmnopqrstuvwxyz";

/// `n` dev words: one seeded edit (delete, substitute, insert, swap — never the first letter
/// — or an inflection suffix) of a random vocabulary word of 5+ letters, and one stranger
/// (random letters) for every four. Words that are themselves in the vocabulary are skipped.
pub fn dev_words(keys: &[String], n: usize, seed: u64) -> Vec<String> {
    let known: HashSet<&str> = keys.iter().map(String::as_str).collect();
    let pool: Vec<&String> = keys.iter().filter(|k| k.len() >= 5 && k.bytes().all(|b| b.is_ascii_lowercase())).collect();
    let mut out = Vec::new();
    let mut state = seed;
    let mut next = || {
        state = mix(state);
        state
    };
    while out.len() < n && !pool.is_empty() {
        let mut w: Vec<u8> = if out.len() % 5 == 4 {
            let len = 5 + (next() % 6) as usize;
            (0..len).map(|_| LETTERS[(next() % 26) as usize]).collect()
        } else {
            let mut w = pool[(next() % pool.len() as u64) as usize].as_bytes().to_vec();
            let pos = 1 + (next() % (w.len() as u64 - 1)) as usize;
            let letter = LETTERS[(next() % 26) as usize];
            match next() % 5 {
                0 => drop(w.remove(pos)),
                1 => w[pos] = letter,
                2 => w.insert(pos, letter),
                3 if pos + 1 < w.len() => w.swap(pos, pos + 1),
                _ => w.extend_from_slice([&b"s"[..], b"ed", b"ing", b"ly"][(next() % 4) as usize]),
            }
            w
        };
        w.truncate(24);
        let word = String::from_utf8(w).unwrap_or_default();
        if !known.contains(word.as_str()) {
            out.push(word);
        }
    }
    out
}

/// The scorer over the whole vocabulary (same rules: threshold, strict compatibility, ties to
/// the lower id), with the key vectors computed once.
pub struct Exhaustive {
    vectors: Vec<Option<HyperVector10k>>,
}

impl Exhaustive {
    pub fn new(vocab: &FuzzyVocab) -> Self {
        Self { vectors: vocab.keys().iter().map(|k| encode_trigrams(k)).collect() }
    }

    pub fn best(&self, vocab: &FuzzyVocab, word: &str, threshold: f32, strict: bool) -> Option<u32> {
        let hv = encode_trigrams(word)?;
        let mut best: Option<(f32, u32)> = None;
        for (id, v) in self.vectors.iter().enumerate() {
            let Some(v) = v else { continue };
            let sim = hv.similarity(v);
            if sim < threshold || best.is_some_and(|(b, _)| sim <= b) {
                continue;
            }
            if !strict || fuzzy_compatible(word, &vocab.keys()[id]) {
                best = Some((sim, id as u32));
            }
        }
        best.map(|(_, id)| id)
    }
}

/// One candidate generator's dev result.
pub struct WordRow {
    pub label: String,
    /// Same answer (word or "no match") as the whole-vocabulary scorer.
    pub agree: usize,
    /// The whole-vocabulary scorer found a word but this shortlist missed it.
    pub missed: usize,
    /// Words given a match.
    pub found: usize,
    pub n: usize,
    pub micros: f64,
    pub index_mb: f64,
    pub build_secs: f64,
}

/// Scores the old generator and each FlyHash setup on `words`.
pub fn compare(vocab: &FuzzyVocab, words: &[String], threshold: f32, strict: bool, setups: &[FlyFile]) -> Vec<WordRow> {
    let ex = Exhaustive::new(vocab);
    let truth: Vec<Option<u32>> = words.iter().map(|w| ex.best(vocab, w, threshold, strict)).collect();
    let tally = |label: String, answers: Vec<Option<u32>>, secs: f64, index_mb: f64, build_secs: f64| {
        let agree = answers.iter().zip(&truth).filter(|(a, t)| a == t).count();
        let missed = answers.iter().zip(&truth).filter(|(a, t)| t.is_some() && a != t).count();
        let found = answers.iter().filter(|a| a.is_some()).count();
        WordRow { label, agree, missed, found, n: words.len(), micros: 1e6 * secs / words.len().max(1) as f64, index_mb, build_secs }
    };
    let mut rows = Vec::new();
    let started = Instant::now();
    let old: Vec<Option<u32>> = words
        .iter()
        .map(|w| vocab.candidates(w).and_then(|c| vocab.score(w, c, threshold, strict)).map(|(_, _, id)| id))
        .collect();
    let secs = started.elapsed().as_secs_f64();
    rows.push(tally("whole vocabulary (reference)".into(), truth.clone(), f64::NAN, 0.0, 0.0));
    rows.push(tally("old (trigram postings, 32)".into(), old, secs, vocab.postings_bytes() as f64 / 1e6, 0.0));
    for f in setups {
        let built = Instant::now();
        let fly = FlyWords::build(f, vocab.keys());
        let build_secs = built.elapsed().as_secs_f64();
        let started = Instant::now();
        let answers: Vec<Option<u32>> = words
            .iter()
            .map(|w| {
                if codec_lang::extract_trigrams(w).len() < 2 {
                    return None;
                }
                vocab.score(w, fly.candidates(w), threshold, strict).map(|(_, _, id)| id)
            })
            .collect();
        let label = format!(
            "{}x, {}%, {} inputs, {} trigram dims, shortlist {}",
            f.words.expansion, f.words.active_percent, f.words.inputs, f.word_inputs, f.word_shortlist
        );
        let mb = fly.index.bytes() as f64 / 1e6;
        rows.push(tally(label, answers, started.elapsed().as_secs_f64(), mb, build_secs));
    }
    rows
}

pub fn format_rows(rows: &[WordRow]) -> String {
    let mut s = String::from("| candidates | agree with whole-vocabulary scorer | missed a match | words matched | µs per word | index MB | build s |\n|---|---|---|---|---|---|---|\n");
    for r in rows {
        let _ = writeln!(
            s,
            "| {} | {:.4} ({}/{}) | {} | {} | {:.1} | {:.1} | {:.1} |",
            r.label, r.agree as f64 / r.n.max(1) as f64, r.agree, r.n, r.missed, r.found, r.micros, r.index_mb, r.build_secs
        );
    }
    s
}
