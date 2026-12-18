//! Carryover: a prediction is the current paragraph's concepts plus the predicted transitions.
//!
//! `score(b) = w · idf(b)·[b ∈ current] / Σ idf  +  (1 − w) · t(b) / Σ t`, where `t` are the
//! transition scores of the neurons or of the per-concept counts. The predicted concepts are the
//! K highest scores. The predicted vector is the same mix of vote totals: `w · A + (1 − w) · B`,
//! thresholded, where `A` bundles the current concepts by normalized IDF and `B` the predicted
//! transitions by normalized score (with `w = 1` it is the current paragraph's own vector).
//!
//! `w` is chosen on a dev split of the training books, from [`GRID`], by mean similarity.

use std::collections::HashMap;

use hdc_math::{HyperVector10k, WeightedBundle};

use super::reservoir::Bag;
use crate::encode::idf::ConceptIdf;
use crate::encode::memory::{ConceptMemory, VectorKind};

/// Carryover weights tried on the dev split.
pub const GRID: [f64; 11] = [0.0, 0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8, 0.9, 1.0];

/// Integer resolution of the bundle weights.
const SCALE: f64 = 10_000.0;

/// Combined scores, highest first (ties: lower id).
pub fn combine(current: &Bag, idf: &ConceptIdf, transitions: &[(u64, f64)], w: f64) -> Vec<(u64, f64)> {
    let mut score: HashMap<u64, f64> = HashMap::new();
    let idf_sum: f64 = current.iter().map(|c| f64::from(idf.weight(c.0))).sum();
    if idf_sum > 0.0 {
        for c in current {
            *score.entry(c.0).or_insert(0.0) += w * f64::from(idf.weight(c.0)) / idf_sum;
        }
    }
    let t_sum: f64 = transitions.iter().map(|t| t.1).sum();
    if t_sum > 0.0 {
        for (id, s) in transitions {
            *score.entry(*id).or_insert(0.0) += (1.0 - w) * s / t_sum;
        }
    }
    let mut out: Vec<(u64, f64)> = score.into_iter().filter(|s| s.1 > 0.0).collect();
    out.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
    out
}

/// The two vote totals a prediction mixes: current concepts (A) and transitions (B).
pub struct Parts {
    a: Box<WeightedBundle>,
    b: Box<WeightedBundle>,
}

fn bundle(concepts: &ConceptMemory, items: impl Iterator<Item = (u64, f64)>) -> Box<WeightedBundle> {
    let mut acc = Box::new(WeightedBundle::new());
    for (id, s) in items {
        let w = (s * SCALE).round() as i32;
        if let (true, Some(v)) = (w > 0, concepts.vector_of(id, VectorKind::Atomic)) {
            acc.add(v, w);
        }
    }
    acc
}

impl Parts {
    pub fn new(concepts: &ConceptMemory, current: &Bag, idf: &ConceptIdf, transitions: &[(u64, f64)]) -> Self {
        let idf_sum: f64 = current.iter().map(|c| f64::from(idf.weight(c.0))).sum();
        let t_sum: f64 = transitions.iter().map(|t| t.1).sum();
        let a = bundle(concepts, current.iter().filter(|_| idf_sum > 0.0).map(|c| (c.0, f64::from(idf.weight(c.0)) / idf_sum)));
        let b = bundle(concepts, transitions.iter().filter(|_| t_sum > 0.0).map(|t| (t.0, t.1 / t_sum)));
        Self { a, b }
    }

    /// The predicted vector for carryover weight `w` (`None` when both parts are empty).
    pub fn vector(&self, w: f64) -> Option<HyperVector10k> {
        let (wa, wb) = match (self.a.operands() > 0, self.b.operands() > 0) {
            (false, false) => return None,
            (true, false) => (1.0, 0.0),
            (false, true) => (0.0, 1.0),
            _ => (w, 1.0 - w),
        };
        let tie = HyperVector10k::from_seed(0x9E37_79B9_7F4A_7C15);
        let (sa, sb) = (self.a.sums(), self.b.sums());
        let mut out = [0u64; HyperVector10k::WORDS];
        for (word, slot) in out.iter_mut().enumerate() {
            for bit in 0..64 {
                let i = word * 64 + bit;
                let s = wa * f64::from(sa[i]) + wb * f64::from(sb[i]);
                if s > 0.0 || (s == 0.0 && (tie.0[word] >> bit) & 1 == 1) {
                    *slot |= 1u64 << bit;
                }
            }
        }
        Some(HyperVector10k(out))
    }
}

/// The K predicted concepts and the predicted paragraph vector for carryover weight `w`.
pub fn predict(
    concepts: &ConceptMemory,
    current: &Bag,
    idf: &ConceptIdf,
    transitions: &[(u64, f64)],
    w: f64,
    top_k: usize,
) -> (Vec<u64>, Option<HyperVector10k>) {
    let ids = combine(current, idf, transitions, w).into_iter().take(top_k).map(|c| c.0).collect();
    (ids, Parts::new(concepts, current, idf, transitions).vector(w))
}

/// Dev similarity totals for every weight of [`GRID`], one prediction at a time.
#[derive(Clone, Debug, Default)]
pub struct Tally {
    totals: [f64; GRID.len()],
    pub n: usize,
}

impl Tally {
    pub fn add(&mut self, parts: &Parts, actual: &HyperVector10k) {
        for (k, &w) in GRID.iter().enumerate() {
            self.totals[k] += parts.vector(w).map_or(0.5, |v| f64::from(v.similarity(actual)));
        }
        self.n += 1;
    }

    /// The best weight (ties: the higher) and the mean similarity of every weight.
    pub fn choose(&self) -> (f64, Vec<(f64, f64)>) {
        let table: Vec<(f64, f64)> = GRID.iter().zip(self.totals).map(|(&w, t)| (w, t / self.n.max(1) as f64)).collect();
        let best = table.iter().fold((1.0, f64::MIN), |b, &(w, s)| if s >= b.1 { (w, s) } else { b });
        (best.0, table)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn weights_mix_carryover_and_transitions() {
        let mut idf = ConceptIdf::default();
        for p in [vec![(1, 1)], vec![(2, 1)], vec![(3, 1)]] {
            idf.add_paragraph(&p);
        }
        let cur: Bag = vec![(1, 1)];
        let t = vec![(2, 3.0), (3, 1.0)];
        assert_eq!(combine(&cur, &idf, &t, 1.0), vec![(1, 1.0)]);
        let only_t = combine(&cur, &idf, &t, 0.0);
        assert_eq!(only_t.iter().map(|c| c.0).collect::<Vec<_>>(), vec![2, 3]);
        assert!((only_t[0].1 - 0.75).abs() < 1e-9);
        let mid = combine(&cur, &idf, &t, 0.5);
        assert_eq!(mid[0], (1, 0.5));
    }
}
