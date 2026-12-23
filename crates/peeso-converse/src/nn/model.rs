//! The network: a bidirectional GRU encoder over the frame's tokens, a GRU decoder, dot
//! attention over the encoder states (Luong style, so the decoder's input projections are
//! computed for the whole sentence at once in training), output tied to the word embeddings,
//! and a copy switch (pointer-generator): each output word is either generated from the
//! vocabulary or copied from a frame position, so names, numbers and the user's own words come
//! out exactly as the frame has them. No transformer anywhere.

use candle_core::{D, DType, Device, IndexOp, Module, Result, Tensor};
use candle_nn::{Embedding, Init, Linear, VarBuilder, linear, ops};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Config {
    pub vocab: usize,
    pub emb: usize,
    /// Encoder hidden size per direction.
    pub enc: usize,
    pub dec: usize,
}

impl Config {
    pub fn small(vocab: usize) -> Self {
        Self { vocab, emb: 256, enc: 256, dec: 512 }
    }
}

/// A GRU whose input projection is applied by the caller (to a whole sequence at once).
pub struct Gru {
    pub ih: Linear,
    hh: Linear,
}

impl Gru {
    fn new(input: usize, hidden: usize, vb: VarBuilder) -> Result<Self> {
        Ok(Self { ih: linear(input, 3 * hidden, vb.pp("ih"))?, hh: linear(hidden, 3 * hidden, vb.pp("hh"))? })
    }

    /// One step from the projected input `xi` (`[B, 3H]`) and the state `h` (`[B, H]`).
    pub fn step(&self, xi: &Tensor, h: &Tensor) -> Result<Tensor> {
        let hh = self.hh.forward(h)?;
        let (xi, hh) = (xi.chunk(3, 1)?, hh.chunk(3, 1)?);
        let r = ops::sigmoid(&(&xi[0] + &hh[0])?)?;
        let z = ops::sigmoid(&(&xi[1] + &hh[1])?)?;
        let n = (&xi[2] + (r * &hh[2])?)?.tanh()?;
        (z.affine(-1.0, 1.0)? * n)? + (z * h)?
    }
}

pub struct Network {
    pub cfg: Config,
    pub emb: Embedding,
    fwd: Gru,
    bwd: Gru,
    init: Linear,
    pub dec: Gru,
    key: Linear,
    comb: Linear,
    switch: Linear,
}

/// What the encoder gives the decoder.
pub struct Encoded {
    /// `[B, S, 2E]`
    pub states: Tensor,
    /// `[B, S, D]`, the states as attention keys.
    pub keys: Tensor,
    /// `[B, S]`, 1 for real tokens.
    pub mask: Tensor,
    /// `[B, D]`
    pub h0: Tensor,
}

/// One decoder step's outputs, for every row of the batch.
pub struct Step {
    pub h: Tensor,
    /// `[B, V]` word probabilities.
    pub vocab: Tensor,
    /// `[B, S]` attention (also the copy distribution).
    pub attn: Tensor,
    /// `[B, 1]` chance of generating rather than copying.
    pub switch: Tensor,
}

impl Encoded {
    /// The same encoding for `k` rows (one per beam candidate).
    pub fn repeat(&self, k: usize) -> Result<Self> {
        Ok(Self { states: self.states.repeat((k, 1, 1))?, keys: self.keys.repeat((k, 1, 1))?, mask: self.mask.repeat((k, 1))?, h0: self.h0.repeat((k, 1))? })
    }
}

impl Network {
    pub fn new(cfg: Config, vb: VarBuilder) -> Result<Self> {
        let both = 2 * cfg.enc;
        Ok(Self {
            cfg,
            emb: Embedding::new(vb.pp("emb").get_with_hints((cfg.vocab, cfg.emb), "weight", Init::Randn { mean: 0.0, stdev: 0.1 })?, cfg.emb),
            fwd: Gru::new(cfg.emb, cfg.enc, vb.pp("enc_fwd"))?,
            bwd: Gru::new(cfg.emb, cfg.enc, vb.pp("enc_bwd"))?,
            init: linear(both, cfg.dec, vb.pp("init"))?,
            dec: Gru::new(cfg.emb, cfg.dec, vb.pp("dec"))?,
            key: linear(both, cfg.dec, vb.pp("key"))?,
            comb: linear(cfg.dec + both, cfg.emb, vb.pp("comb"))?,
            switch: linear(cfg.dec + both + cfg.emb, 1, vb.pp("gen"))?,
        })
    }

    /// Encodes `src` (`[B, S]` token ids) with `mask` (`[B, S]`, 1.0 for real tokens).
    pub fn encode(&self, src: &Tensor, mask: &Tensor) -> Result<Encoded> {
        let (b, s) = src.dims2()?;
        let e = self.emb.forward(src)?;
        let run = |g: &Gru, order: Vec<usize>| -> Result<Vec<Tensor>> {
            let xi = g.ih.forward(&e)?;
            let mut h = Tensor::zeros((b, self.cfg.enc), DType::F32, src.device())?;
            let mut out = vec![h.clone(); s];
            for t in order {
                let m = mask.i((.., t..t + 1))?;
                let new = g.step(&xi.i((.., t, ..))?, &h)?;
                h = (new.broadcast_mul(&m)? + h.broadcast_mul(&m.affine(-1.0, 1.0)?)?)?;
                out[t] = h.clone();
            }
            Ok(out)
        };
        let f = Tensor::stack(&run(&self.fwd, (0..s).collect())?, 1)?;
        let bk = Tensor::stack(&run(&self.bwd, (0..s).rev().collect())?, 1)?;
        let states = Tensor::cat(&[f, bk], 2)?;
        let m3 = mask.unsqueeze(2)?;
        let mean = states.broadcast_mul(&m3)?.sum(1)?.broadcast_div(&mask.sum_keepdim(1)?)?;
        Ok(Encoded { keys: self.key.forward(&states)?, h0: self.init.forward(&mean)?.tanh()?, states, mask: mask.clone() })
    }

    fn attend(&self, enc: &Encoded, hd: &Tensor) -> Result<(Tensor, Tensor)> {
        // hd: [B, T, D] → scores [B, T, S]
        let scores = hd.matmul(&enc.keys.transpose(1, 2)?.contiguous()?)?;
        let bias = (enc.mask.affine(1e9, -1e9)?).unsqueeze(1)?;
        let attn = ops::softmax(&scores.broadcast_add(&bias)?, D::Minus1)?;
        let ctx = attn.matmul(&enc.states)?;
        Ok((attn, ctx))
    }

    /// Teacher-forced training loss. `tgt_in` and `tgt_out` are `[B, T]`; `vocab_ok` (`[B*T]`)
    /// is 1 where the target word is in the vocabulary; `copy` (`[B, T, S]`) is 1 where the
    /// frame token equals the target word; `tmask` (`[B*T]`) is 1 on real target positions.
    pub fn loss(&self, enc: &Encoded, tgt_in: &Tensor, tgt_out: &Tensor, vocab_ok: &Tensor, copy: &Tensor, tmask: &Tensor) -> Result<Tensor> {
        let (b, t) = tgt_in.dims2()?;
        let e = self.emb.forward(tgt_in)?;
        let xi = self.dec.ih.forward(&e)?;
        let mut h = enc.h0.clone();
        let mut hs = Vec::with_capacity(t);
        for i in 0..t {
            h = self.dec.step(&xi.i((.., i, ..))?, &h)?;
            hs.push(h.clone());
        }
        let hd = Tensor::stack(&hs, 1)?;
        let (attn, ctx) = self.attend(enc, &hd)?;
        let hc = Tensor::cat(&[&hd, &ctx], 2)?;
        let comb = self.comb.forward(&hc)?.tanh()?.reshape((b * t, self.cfg.emb))?;
        let logits = comb.matmul(&self.emb.embeddings().t()?)?;
        let logp = ops::log_softmax(&logits, D::Minus1)?;
        let p_word = logp.gather(&tgt_out.reshape((b * t, 1))?, 1)?.exp()?.squeeze(1)?.mul(vocab_ok)?;
        let switch = ops::sigmoid(&self.switch.forward(&Tensor::cat(&[&hc, &e], 2)?)?)?.reshape(b * t)?;
        let p_copy = attn.mul(copy)?.sum(D::Minus1)?.reshape(b * t)?;
        let p = ((switch.mul(&p_word)? + switch.affine(-1.0, 1.0)?.mul(&p_copy)?)? + 1e-9)?;
        let nll = p.log()?.neg()?.mul(tmask)?;
        nll.sum_all()?.broadcast_div(&tmask.sum_all()?)
    }

    /// One decoding step for every row: `prev` (`[B]` ids), state `h` (`[B, D]`).
    pub fn step(&self, enc: &Encoded, prev: &Tensor, h: &Tensor) -> Result<Step> {
        let e = self.emb.forward(prev)?;
        let h = self.dec.step(&self.dec.ih.forward(&e)?, h)?;
        let (attn, ctx) = self.attend(enc, &h.unsqueeze(1)?)?;
        let (attn, ctx) = (attn.squeeze(1)?, ctx.squeeze(1)?);
        let hc = Tensor::cat(&[&h, &ctx], 1)?;
        let comb = self.comb.forward(&hc)?.tanh()?;
        let vocab = ops::softmax_last_dim(&comb.matmul(&self.emb.embeddings().t()?)?)?;
        let switch = ops::sigmoid(&self.switch.forward(&Tensor::cat(&[&hc, &e], 1)?)?)?;
        Ok(Step { h, vocab, attn, switch })
    }
}

/// Number of trained parameters.
pub fn parameters(vars: &candle_nn::VarMap) -> usize {
    vars.all_vars().iter().map(|v| v.elem_count()).sum()
}

pub fn device() -> Device {
    Device::Cpu
}
