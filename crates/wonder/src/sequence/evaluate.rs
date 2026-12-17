//! Held-out scoring of next-paragraph prediction against two baselines (K random concepts,
//! and the K most frequent concepts), plus "repeat the previous paragraph" for context.
//!
//! Every predictor is scored the same two ways: Hamming similarity of its paragraph vector
//! to the real next paragraph's vector, and precision/recall of its K concepts against the
//! next paragraph's concepts. The model's raw unbound vector is reported too.

use hdc_math::HyperVector10k;

use super::SequenceMemory;
use super::context_vector;
use super::reservoir::Bag;
use super::transition::TransitionMemory;
use crate::encode::idf::ConceptIdf;
use crate::encode::memory::{ConceptMemory, VectorKind};
use crate::encode::store::EncodedBook;
use crate::encode::vector::{VectorConfig, paragraph_vector_with};
use crate::eval::splitmix;

/// Candidate concepts for cleanup and the random baseline, with their atomic vectors.
pub struct Cleanup<'a> {
    pub items: Vec<(u64, &'a HyperVector10k)>,
}

impl<'a> Cleanup<'a> {
    pub fn new(memory: &'a ConceptMemory, mut ids: Vec<u64>) -> Self {
        ids.sort_unstable();
        ids.dedup();
        Self { items: ids.into_iter().filter_map(|id| memory.vector_of(id, VectorKind::Atomic).map(|v| (id, v))).collect() }
    }

    /// The `k` candidates most similar to `query` (ties: lower id first).
    pub fn top(&self, query: &HyperVector10k, k: usize) -> Vec<u64> {
        let mut best: Vec<(u32, u64)> = Vec::with_capacity(k + 1);
        for (id, v) in &self.items {
            let s = query.matching_bits(v);
            if best.len() < k || best.last().is_some_and(|&(bs, bid)| s > bs || (s == bs && *id < bid)) {
                let pos = best.partition_point(|&(bs, bid)| bs > s || (bs == s && bid < *id));
                best.insert(pos, (s, *id));
                best.truncate(k);
            }
        }
        best.into_iter().map(|(_, id)| id).collect()
    }
}

/// Atomic vectors with IDF weights: the paragraph-vector setup chosen for Phase 3.
pub fn vector_config(idf: &ConceptIdf) -> VectorConfig<'_> {
    VectorConfig { kind: VectorKind::Atomic, neighbours: 0, idf: Some(idf) }
}

/// One book's paragraphs that have a vector, in reading order.
pub struct Sequence {
    pub book: u32,
    pub indices: Vec<u32>,
    pub bags: Vec<Bag>,
    pub vectors: Vec<HyperVector10k>,
}

pub fn sequence_of(memory: &ConceptMemory, idf: &ConceptIdf, book: &EncodedBook) -> Sequence {
    let cfg = vector_config(idf);
    let mut s = Sequence { book: book.book_id, indices: Vec::new(), bags: Vec::new(), vectors: Vec::new() };
    for p in &book.paragraphs {
        if let Some(v) = paragraph_vector_with(memory, &p.concepts, &cfg) {
            s.indices.push(p.index);
            s.bags.push(p.concepts.clone());
            s.vectors.push(v);
        }
    }
    s
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Score {
    pub steps: usize,
    pub similarity_sum: f64,
    pub hits: usize,
    pub predicted: usize,
    pub actual: usize,
}

impl Score {
    fn add(&mut self, similarity: f32, predicted: &[u64], actual: &Bag) {
        self.steps += 1;
        self.similarity_sum += f64::from(similarity);
        self.predicted += predicted.len();
        self.actual += actual.len();
        self.hits += predicted.iter().filter(|id| actual.binary_search_by_key(*id, |c| c.0).is_ok()).count();
    }
    pub fn similarity(&self) -> f64 {
        self.similarity_sum / self.steps.max(1) as f64
    }
    pub fn precision(&self) -> f64 {
        self.hits as f64 / self.predicted.max(1) as f64
    }
    pub fn recall(&self) -> f64 {
        self.hits as f64 / self.actual.max(1) as f64
    }
}

/// Paired per-step difference in similarity (model minus baseline).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Paired {
    n: usize,
    sum: f64,
    sum_sq: f64,
    pub wins: usize,
}

impl Paired {
    fn add(&mut self, d: f64) {
        self.n += 1;
        self.sum += d;
        self.sum_sq += d * d;
        self.wins += usize::from(d > 0.0);
    }
    pub fn mean(&self) -> f64 {
        self.sum / self.n.max(1) as f64
    }
    /// Standard error of the mean difference.
    pub fn std_err(&self) -> f64 {
        if self.n < 2 {
            return f64::INFINITY;
        }
        let n = self.n as f64;
        ((self.sum_sq / n - self.mean().powi(2)).max(0.0) / (n - 1.0)).sqrt()
    }
    /// The model is better by more than two standard errors.
    pub fn beats(&self) -> bool {
        self.mean() > 2.0 * self.std_err()
    }
    pub fn win_rate(&self) -> f64 {
        self.wins as f64 / self.n.max(1) as f64
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Scores {
    pub model_raw: Score,
    pub model: Score,
    pub random: Score,
    pub frequent: Score,
    pub previous: Score,
    /// Previous paragraph's 10 (K) highest-IDF concepts, for recall@K on equal terms.
    pub previous_k: Score,
    /// Phase 3b: per-concept transitions plus carryover.
    pub transition: Score,
    pub vs_random: Paired,
    pub vs_frequent: Paired,
    pub vs_previous: Paired,
    pub transition_vs_random: Paired,
    pub transition_vs_frequent: Paired,
    pub transition_vs_previous: Paired,
}

pub struct Predictors<'a> {
    pub memory: &'a ConceptMemory,
    pub idf: &'a ConceptIdf,
    pub cleanup: &'a Cleanup<'a>,
    pub frequent: &'a [u64],
    pub transitions: &'a TransitionMemory,
    pub context_len: usize,
    pub top_k: usize,
    pub seed: u64,
}

impl Predictors<'_> {
    fn bag_vector(&self, ids: &[u64]) -> Option<HyperVector10k> {
        let bag: Bag = ids.iter().map(|&id| (id, 1)).collect();
        paragraph_vector_with(self.memory, &bag, &vector_config(self.idf))
    }

    /// Scores every next-paragraph prediction in `sequences` with the memory vector `mv`.
    pub fn score(&self, mv: &HyperVector10k, sequences: &[Sequence]) -> Scores {
        let mut out = Scores::default();
        let frequent_vec = self.bag_vector(self.frequent).unwrap_or_else(HyperVector10k::zero);
        let mut step = 0u64;
        for seq in sequences {
            for t in 1..seq.vectors.len() {
                step += 1;
                let (actual, actual_bag) = (&seq.vectors[t], &seq.bags[t]);
                let ctx = context_vector(&seq.vectors[t.saturating_sub(self.context_len)..t]).expect("t >= 1");
                let raw = SequenceMemory::predict(mv, &ctx);
                out.model_raw.add(raw.similarity(actual), &[], actual_bag);
                let concepts = self.cleanup.top(&raw, self.top_k);
                let model_sim = self.bag_vector(&concepts).map_or(0.5, |v| v.similarity(actual));
                out.model.add(model_sim, &concepts, actual_bag);

                let n = self.cleanup.items.len() as u64;
                let random: Vec<u64> = (0..self.top_k as u64)
                    .map(|i| self.cleanup.items[(splitmix(self.seed ^ (step << 8) ^ i) % n) as usize].0)
                    .collect();
                let random_sim = self.bag_vector(&random).map_or(0.5, |v| v.similarity(actual));
                out.random.add(random_sim, &random, actual_bag);
                let frequent_sim = frequent_vec.similarity(actual);
                out.frequent.add(frequent_sim, self.frequent, actual_bag);
                let prev: Vec<u64> = seq.bags[t - 1].iter().map(|c| c.0).collect();
                let previous_sim = seq.vectors[t - 1].similarity(actual);
                out.previous.add(previous_sim, &prev, actual_bag);
                let mut by_idf = prev.clone();
                by_idf.sort_by(|a, b| self.idf.weight(*b).total_cmp(&self.idf.weight(*a)).then(a.cmp(b)));
                by_idf.truncate(self.top_k);
                let prev_k_sim = self.bag_vector(&by_idf).map_or(0.5, |v| v.similarity(actual));
                out.previous_k.add(prev_k_sim, &by_idf, actual_bag);

                let trans = self.transitions.predict(&seq.bags[t - 1], self.idf, self.top_k);
                let trans_sim = self.bag_vector(&trans).map_or(0.5, |v| v.similarity(actual));
                out.transition.add(trans_sim, &trans, actual_bag);

                let d = |a: f32, b: f32| f64::from(a) - f64::from(b);
                out.vs_random.add(d(model_sim, random_sim));
                out.vs_frequent.add(d(model_sim, frequent_sim));
                out.vs_previous.add(d(model_sim, previous_sim));
                out.transition_vs_random.add(d(trans_sim, random_sim));
                out.transition_vs_frequent.add(d(trans_sim, frequent_sim));
                out.transition_vs_previous.add(d(trans_sim, previous_sim));
            }
        }
        out
    }
}
