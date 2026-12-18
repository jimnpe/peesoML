//! Phase 3b: per-concept transition memory. For every concept, the concepts that appeared in
//! the *next* paragraph, as decayed counts, keeping at most `top_n` per concept
//! (Space-Saving: a new concept replaces the weakest entry and inherits its count + 1), so
//! memory is bounded by `concepts × top_n` however much is read.
//!
//! Prediction mixes carryover (the current paragraph's own concepts) with the summed
//! transitions of those concepts, both IDF-weighted and normalized:
//! `score(b) = carry · idf(b)·[b ∈ current] / Σ idf  +  (1 − carry) · Σ_a idf(a)·P(b|a) / Σ idf(a)`.
//! Counts only; no text.

use std::collections::HashMap;
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use super::reservoir::Bag;
use crate::encode::idf::ConceptIdf;

const MAGIC: &[u8; 8] = b"WONDTRN1";

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TransitionConfig {
    /// Next-paragraph concepts kept per concept.
    pub top_n: usize,
    /// A concept's counts are multiplied by this each time it is updated.
    pub decay: f32,
    /// Weight of carryover versus transitions in prediction (0..=1).
    pub carry: f32,
}

impl Default for TransitionConfig {
    fn default() -> Self {
        Self { top_n: 32, decay: 0.999, carry: 0.5 }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct TransitionMemory {
    pub cfg: TransitionConfig,
    /// concept → (next concept, decayed count), at most `top_n` entries.
    pub next: HashMap<u64, Vec<(u64, f32)>>,
}

impl TransitionMemory {
    pub fn new(cfg: TransitionConfig) -> Self {
        Self { cfg, next: HashMap::new() }
    }

    /// Learns one pair: every concept of `current` points at every concept of `next`.
    pub fn learn(&mut self, current: &Bag, next: &Bag) {
        for (a, _) in current {
            let list = self.next.entry(*a).or_default();
            for e in list.iter_mut() {
                e.1 *= self.cfg.decay;
            }
            for (b, _) in next {
                if let Some(e) = list.iter_mut().find(|e| e.0 == *b) {
                    e.1 += 1.0;
                } else if list.len() < self.cfg.top_n {
                    list.push((*b, 1.0));
                } else if let Some(weakest) = list.iter_mut().min_by(|x, y| x.1.total_cmp(&y.1).then(y.0.cmp(&x.0))) {
                    *weakest = (*b, weakest.1 + 1.0);
                }
            }
        }
    }

    /// The `k` highest-scoring next concepts for a paragraph with concepts `current`.
    pub fn predict(&self, current: &Bag, idf: &ConceptIdf, k: usize) -> Vec<u64> {
        let mut score: HashMap<u64, f64> = HashMap::new();
        let carry = f64::from(self.cfg.carry);
        let idf_sum: f64 = current.iter().map(|(a, _)| f64::from(idf.weight(*a))).sum();
        if idf_sum <= 0.0 {
            return Vec::new();
        }
        for (a, _) in current {
            let w = f64::from(idf.weight(*a)) / idf_sum;
            *score.entry(*a).or_insert(0.0) += carry * w;
            if let Some(list) = self.next.get(a) {
                let total: f64 = list.iter().map(|e| f64::from(e.1)).sum();
                if total > 0.0 {
                    for (b, c) in list {
                        *score.entry(*b).or_insert(0.0) += (1.0 - carry) * w * f64::from(*c) / total;
                    }
                }
            }
        }
        let mut ranked: Vec<(f64, u64)> = score.into_iter().map(|(id, s)| (s, id)).collect();
        ranked.sort_unstable_by(|x, y| y.0.total_cmp(&x.0).then(x.1.cmp(&y.1)));
        ranked.into_iter().take(k).map(|(_, id)| id).collect()
    }

    /// Summed transitions of `current`'s concepts (IDF-weighted, no carryover), the `m`
    /// highest, scores summing to 1.
    pub fn transition_scores(&self, current: &Bag, idf: &ConceptIdf, m: usize) -> Vec<(u64, f64)> {
        let mut score: HashMap<u64, f64> = HashMap::new();
        for (a, _) in current {
            let w = f64::from(idf.weight(*a));
            if let Some(list) = self.next.get(a) {
                let total: f64 = list.iter().map(|e| f64::from(e.1)).sum();
                if total > 0.0 && w > 0.0 {
                    for (b, c) in list {
                        *score.entry(*b).or_insert(0.0) += w * f64::from(*c) / total;
                    }
                }
            }
        }
        let mut ranked: Vec<(u64, f64)> = score.into_iter().collect();
        ranked.sort_by(|x, y| y.1.total_cmp(&x.1).then(x.0.cmp(&y.0)));
        ranked.truncate(m);
        let sum: f64 = ranked.iter().map(|r| r.1).sum();
        if sum > 0.0 {
            for r in &mut ranked {
                r.1 /= sum;
            }
        }
        ranked
    }

    pub fn entries(&self) -> usize {
        self.next.values().map(Vec::len).sum()
    }

    /// Bytes this memory takes on disk (8 + 2 per concept, 12 per entry, plus a header).
    pub fn footprint_bytes(&self) -> usize {
        32 + self.next.len() * 10 + self.entries() * 12
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        let mut out = Vec::with_capacity(self.footprint_bytes());
        out.extend_from_slice(MAGIC);
        out.extend_from_slice(&(self.cfg.top_n as u32).to_le_bytes());
        out.extend_from_slice(&self.cfg.decay.to_le_bytes());
        out.extend_from_slice(&self.cfg.carry.to_le_bytes());
        out.extend_from_slice(&(self.next.len() as u64).to_le_bytes());
        let mut keys: Vec<&u64> = self.next.keys().collect();
        keys.sort_unstable();
        for a in keys {
            let list = &self.next[a];
            out.extend_from_slice(&a.to_le_bytes());
            out.extend_from_slice(&(list.len() as u16).to_le_bytes());
            for (b, c) in list {
                out.extend_from_slice(&b.to_le_bytes());
                out.extend_from_slice(&c.to_le_bytes());
            }
        }
        let tmp = PathBuf::from(format!("{}.tmp", path.display()));
        let mut f = fs::File::create(&tmp)?;
        f.write_all(&out)?;
        f.sync_all()?;
        fs::rename(tmp, path)
    }

    pub fn load(path: &Path) -> io::Result<Self> {
        let mut bytes = Vec::new();
        fs::File::open(path)?.read_to_end(&mut bytes)?;
        let bad = || io::Error::new(io::ErrorKind::InvalidData, "not a wonder transitions file");
        let mut at = 0usize;
        let mut take = |n: usize| -> io::Result<&[u8]> {
            let s = bytes.get(at..at + n).ok_or_else(bad)?;
            at += n;
            Ok(s)
        };
        if take(8)? != MAGIC {
            return Err(bad());
        }
        let b4 = |s: &[u8]| -> [u8; 4] { s.try_into().expect("4 bytes") };
        let b8 = |s: &[u8]| -> [u8; 8] { s.try_into().expect("8 bytes") };
        let top_n = u32::from_le_bytes(b4(take(4)?)) as usize;
        let decay = f32::from_le_bytes(b4(take(4)?));
        let carry = f32::from_le_bytes(b4(take(4)?));
        let count = u64::from_le_bytes(b8(take(8)?)) as usize;
        let mut next = HashMap::with_capacity(count);
        for _ in 0..count {
            let a = u64::from_le_bytes(b8(take(8)?));
            let n = u16::from_le_bytes(take(2)?.try_into().expect("2 bytes")) as usize;
            let mut list = Vec::with_capacity(n);
            for _ in 0..n {
                list.push((u64::from_le_bytes(b8(take(8)?)), f32::from_le_bytes(b4(take(4)?))));
            }
            next.insert(a, list);
        }
        Ok(Self { cfg: TransitionConfig { top_n, decay, carry }, next })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bag(ids: &[u64]) -> Bag {
        ids.iter().map(|&i| (i, 1)).collect()
    }

    #[test]
    fn predicts_learned_successors_and_carryover() {
        let mut idf = ConceptIdf::default();
        for p in [bag(&[1, 2]), bag(&[3]), bag(&[4]), bag(&[5])] {
            idf.add_paragraph(&p);
        }
        let mut m = TransitionMemory::new(TransitionConfig { top_n: 4, decay: 1.0, carry: 0.0 });
        for _ in 0..5 {
            m.learn(&bag(&[1]), &bag(&[3]));
        }
        m.learn(&bag(&[1]), &bag(&[4]));
        assert_eq!(m.predict(&bag(&[1]), &idf, 1), vec![3]);
        m.cfg.carry = 1.0;
        assert_eq!(m.predict(&bag(&[1]), &idf, 1), vec![1]);
    }

    #[test]
    fn stays_bounded_under_many_updates() {
        let mut m = TransitionMemory::new(TransitionConfig { top_n: 5, ..TransitionConfig::default() });
        for i in 0..1000u64 {
            m.learn(&bag(&[1, 2]), &bag(&[100 + i % 50, 200 + i]));
        }
        assert_eq!(m.next.len(), 2);
        assert!(m.next.values().all(|l| l.len() == 5));
        let path = std::env::temp_dir().join(format!("wonder_trn_{}", std::process::id()));
        m.save(&path).unwrap();
        assert_eq!(TransitionMemory::load(&path).unwrap(), m);
        std::fs::remove_file(path).unwrap();
    }
}
