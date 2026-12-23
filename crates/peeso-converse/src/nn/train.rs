//! Training helpers: length-bucketed batches, one optimiser step with gradient clipping,
//! held-out loss, and saving or loading a model directory (`model.safetensors`,
//! `config.json`, `vocab.json`).

use std::path::Path;

use candle_core::{DType, Result};
use candle_nn::{AdamW, Optimizer, ParamsAdamW, VarBuilder, VarMap};

use super::batch::{Example, batch};
use super::model::{Config, Network, device};
use super::vocab::Vocab;
use crate::phrasing::Rng;

pub const MAX_SRC: usize = 64;
pub const MAX_TGT: usize = 48;

pub fn fits(e: &Example) -> bool {
    e.src.len() <= MAX_SRC && e.tgt.len() < MAX_TGT
}

/// Splits `order` into batches of `size`, grouping similar target lengths (within windows of
/// 50 batches) so little padding is computed, then shuffles the batches.
pub fn buckets(order: &[usize], ex: &[Example], size: usize, seed: u64) -> Vec<Vec<usize>> {
    let mut out = Vec::new();
    for window in order.chunks(size * 50) {
        let mut w = window.to_vec();
        w.sort_by_key(|&i| (ex[i].tgt.len(), ex[i].src.len()));
        out.extend(w.chunks(size).map(<[usize]>::to_vec));
    }
    let mut rng = Rng::new(seed);
    for i in (1..out.len()).rev() {
        out.swap(i, rng.below(i + 1));
    }
    out
}

pub struct Trainer {
    pub vars: VarMap,
    pub model: Network,
    opt: AdamW,
    pub clip: f64,
}

impl Trainer {
    pub fn new(cfg: Config, lr: f64) -> Result<Self> {
        let vars = VarMap::new();
        let model = Network::new(cfg, VarBuilder::from_varmap(&vars, DType::F32, &device()))?;
        let opt = AdamW::new(vars.all_vars(), ParamsAdamW { lr, weight_decay: 0.0, ..Default::default() })?;
        Ok(Self { vars, model, opt, clip: 1.0 })
    }

    pub fn set_lr(&mut self, lr: f64) {
        self.opt.set_learning_rate(lr);
    }

    /// One step on these examples; returns (mean loss per word, words).
    pub fn step(&mut self, ex: &[&Example], v: &Vocab) -> Result<(f32, usize)> {
        let b = batch(ex, v, &device())?;
        let enc = self.model.encode(&b.src, &b.mask)?;
        let loss = self.model.loss(&enc, &b.tgt_in, &b.tgt_out, &b.vocab_ok, &b.copy, &b.tmask)?;
        let mut grads = loss.backward()?;
        let vars = self.vars.all_vars();
        let mut sq = 0f64;
        for var in &vars {
            if let Some(g) = grads.get(var.as_tensor()) {
                sq += g.sqr()?.sum_all()?.to_scalar::<f32>()? as f64;
            }
        }
        let norm = sq.sqrt();
        if norm > self.clip {
            let k = self.clip / norm;
            for var in &vars {
                if let Some(g) = grads.remove(var.as_tensor()) {
                    grads.insert(var.as_tensor(), g.affine(k, 0.0)?);
                }
            }
        }
        self.opt.step(&grads)?;
        Ok((loss.to_scalar::<f32>()?, b.words))
    }
}

/// Mean loss per word over `ex` (no training).
pub fn loss(m: &Network, ex: &[&Example], v: &Vocab, size: usize) -> Result<f32> {
    let (mut total, mut words) = (0f64, 0usize);
    for chunk in ex.chunks(size) {
        let b = batch(chunk, v, &device())?;
        let enc = m.encode(&b.src, &b.mask)?;
        let l = m.loss(&enc, &b.tgt_in, &b.tgt_out, &b.vocab_ok, &b.copy, &b.tmask)?.detach();
        total += l.to_scalar::<f32>()? as f64 * b.words as f64;
        words += b.words;
    }
    Ok((total / words.max(1) as f64) as f32)
}

/// A loaded model: the network, its vocabulary and its casing table.
pub struct Loaded {
    pub model: Network,
    pub vocab: Vocab,
    pub casing: Vec<(String, String)>,
}

/// Writes the casing table (see [`super::vocab::casing`]) beside the weights.
pub fn save_casing(dir: &Path, casing: &[(String, String)]) -> Result<()> {
    std::fs::create_dir_all(dir)?;
    std::fs::write(dir.join("casing.json"), serde_json::to_string(casing).map_err(candle_core::Error::wrap)?)?;
    Ok(())
}

pub fn save(dir: &Path, vars: &VarMap, cfg: &Config, v: &Vocab) -> Result<()> {
    std::fs::create_dir_all(dir)?;
    vars.save(dir.join("model.safetensors"))?;
    std::fs::write(dir.join("config.json"), serde_json::to_string(cfg).map_err(candle_core::Error::wrap)?)?;
    v.save(&dir.join("vocab.json"))?;
    Ok(())
}

/// Loads a saved model read-only (memory-mapped weights).
pub fn load(dir: &Path) -> Result<Loaded> {
    let cfg: Config = serde_json::from_str(&std::fs::read_to_string(dir.join("config.json"))?).map_err(candle_core::Error::wrap)?;
    let v = Vocab::load(&dir.join("vocab.json"))?;
    // SAFETY: the weights file is only read, and the model directory is never written while loaded.
    let vb = unsafe { VarBuilder::from_mmaped_safetensors(&[dir.join("model.safetensors")], DType::F32, &device())? };
    let casing = std::fs::read_to_string(dir.join("casing.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    Ok(Loaded { model: Network::new(cfg, vb)?, vocab: v, casing })
}
