//! Pairs to tensors. The frame's tokens are the encoder input; the sentence's tokens are the
//! decoder target. Words outside the vocabulary are read as `<unk>` but can still be copied:
//! the copy matrix marks every frame position holding the same word as the target.

use candle_core::{Device, Result, Tensor};

use super::vocab::{BOS, EOS, PAD, UNK, Vocab, tokens};
use crate::{Frame, Pair};

/// The frame as tokens: tags and credit markers as they are, every name split like a sentence.
pub fn source(frame: &Frame) -> Vec<String> {
    let mut out = Vec::new();
    for t in frame.encode() {
        if t.starts_with('<') || t.starts_with('{') {
            out.push(t);
        } else {
            out.extend(tokens(&t));
        }
    }
    out
}

/// One pair, tokenised.
#[derive(Clone, Debug)]
pub struct Example {
    pub src: Vec<String>,
    pub tgt: Vec<String>,
}

impl Example {
    pub fn new(p: &Pair) -> Self {
        Self { src: source(&p.frame), tgt: tokens(&p.text) }
    }
}

pub struct Batch {
    pub src: Tensor,
    pub mask: Tensor,
    pub tgt_in: Tensor,
    pub tgt_out: Tensor,
    pub vocab_ok: Tensor,
    pub copy: Tensor,
    pub tmask: Tensor,
    /// Real target tokens (including the end mark).
    pub words: usize,
}

/// Builds a padded batch; frames longer than `max_src` and sentences longer than `max_tgt`
/// are cut (the caller drops such pairs before training).
pub fn batch(ex: &[&Example], v: &Vocab, dev: &Device) -> Result<Batch> {
    let b = ex.len();
    let s = ex.iter().map(|e| e.src.len()).max().unwrap_or(1).max(1);
    let t = ex.iter().map(|e| e.tgt.len() + 1).max().unwrap_or(1);
    let (mut src, mut mask) = (vec![PAD; b * s], vec![0f32; b * s]);
    let (mut tin, mut tout) = (vec![PAD; b * t], vec![PAD; b * t]);
    let (mut ok, mut tm, mut copy) = (vec![0f32; b * t], vec![0f32; b * t], vec![0f32; b * t * s]);
    let mut words = 0;
    for (i, e) in ex.iter().enumerate() {
        for (j, w) in e.src.iter().enumerate() {
            src[i * s + j] = v.id(w);
            mask[i * s + j] = 1.0;
        }
        for j in 0..=e.tgt.len() {
            let k = i * t + j;
            tin[k] = if j == 0 { BOS } else { v.id(&e.tgt[j - 1]) };
            let out = e.tgt.get(j);
            tout[k] = out.map_or(EOS, |w| v.id(w));
            ok[k] = if tout[k] == UNK { 0.0 } else { 1.0 };
            tm[k] = 1.0;
            words += 1;
            if let Some(w) = out {
                for (q, sw) in e.src.iter().enumerate() {
                    if sw == w {
                        copy[k * s + q] = 1.0;
                    }
                }
            }
        }
    }
    Ok(Batch {
        src: Tensor::from_vec(src, (b, s), dev)?,
        mask: Tensor::from_vec(mask, (b, s), dev)?,
        tgt_in: Tensor::from_vec(tin, (b, t), dev)?,
        tgt_out: Tensor::from_vec(tout, (b, t), dev)?,
        vocab_ok: Tensor::from_vec(ok, b * t, dev)?,
        copy: Tensor::from_vec(copy, (b, t, s), dev)?,
        tmask: Tensor::from_vec(tm, b * t, dev)?,
        words,
    })
}
