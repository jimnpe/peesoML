//! Held-out scoring of next-paragraph prediction. On the same items it scores the neuron model
//! (neurons + carryover), the comparison arm (per-concept transition counts + carryover) and
//! the baselines: K random concepts, the K most frequent concepts and repeat-previous-paragraph.
//!
//! Every predictor is scored by Hamming similarity of its paragraph vector to the real next
//! paragraph's vector, by recall@K of its K concepts, and by recall@K on the next paragraph's
//! new concepts only (those not in the current paragraph).

use hdc_math::HyperVector10k;

use super::carry;
use super::neurons::{Ctx, Frozen};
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
    /// The FlyHash switch: when set, `top` re-ranks a FlyHash shortlist instead of scanning.
    fly: Option<crate::flyhash::vectors::FlyVectors>,
}

impl<'a> Cleanup<'a> {
    pub fn new(memory: &'a ConceptMemory, mut ids: Vec<u64>) -> Self {
        ids.sort_unstable();
        ids.dedup();
        let items = ids.into_iter().filter_map(|id| memory.vector_of(id, VectorKind::Atomic).map(|v| (id, v))).collect();
        Self { items, fly: None }
    }

    /// Turns the FlyHash shortlist on (`vectors.*` settings; projection and index stored in `dir`).
    pub fn with_flyhash(mut self, file: &crate::flyhash::config::FlyFile, dir: &std::path::Path) -> std::io::Result<Self> {
        let vectors: Vec<&HyperVector10k> = self.items.iter().map(|x| x.1).collect();
        let fly = crate::flyhash::vectors::FlyVectors::build_stored(file.vectors, &vectors, file.vector_shortlist, dir, "cleanup")?;
        self.fly = Some(fly);
        Ok(self)
    }

    /// The `k` candidates most similar to `query` (ties: lower id first).
    pub fn top(&self, query: &HyperVector10k, k: usize) -> Vec<u64> {
        if let Some(fly) = &self.fly {
            return fly.nearest(query, |i| self.items[i as usize].1, k).into_iter().map(|(i, _)| self.items[i as usize].0).collect();
        }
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

    /// Like [`top`](Self::top), with each candidate's matching bits.
    pub fn top_scored(&self, query: &HyperVector10k, k: usize) -> Vec<(u64, u32)> {
        let mut out: Vec<(u64, u32)> =
            self.top(query, k).into_iter().filter_map(|id| self.vector(id).map(|v| (id, query.matching_bits(v)))).collect();
        out.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        out
    }

    fn vector(&self, id: u64) -> Option<&HyperVector10k> {
        self.items.binary_search_by_key(&id, |x| x.0).ok().map(|i| self.items[i].1)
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

/// Paired per-step difference in similarity (model minus baseline).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Paired {
    pub n: usize,
    sum: f64,
    sum_sq: f64,
    pub wins: usize,
}

impl Paired {
    pub fn add(&mut self, d: f64) {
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


/// Predictors, in the order of [`Item::preds`].
pub const NAMES: [&str; 6] = ["model", "counts", "random", "most_frequent", "repeat_previous", "repeat_previous_top10"];
const MODEL: usize = 0;
const PREVIOUS: usize = 4;
const PREVIOUS_TOP: usize = 5;

/// A trained model: neurons and the comparison arm, each with its carryover weight.
pub struct Fitted {
    pub neurons: Frozen,
    pub counts: TransitionMemory,
    pub idf: ConceptIdf,
    pub carry_neurons: f64,
    pub carry_counts: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Pred {
    pub ids: Vec<u64>,
    pub sim: f32,
}

/// One next-paragraph prediction by every predictor.
#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub book: u32,
    pub index: u32,
    pub previous_index: u32,
    pub actual: Vec<u64>,
    pub previous: Vec<u64>,
    pub preds: Vec<Pred>,
}

/// Concepts kept from the comparison arm's summed transitions.
pub const COUNTS_READOUT: usize = 50;

pub fn score_sequences(
    concepts: &ConceptMemory,
    fitted: &Fitted,
    cleanup: &Cleanup<'_>,
    sequences: &[Sequence],
    top_k: usize,
    seed: u64,
) -> Vec<Item> {
    let idf = &fitted.idf;
    let cfg = vector_config(idf);
    let ctx = Ctx { concepts, idf, routing: fitted.neurons.routing };
    let bag_vec = |ids: &[u64]| -> Option<HyperVector10k> {
        let bag: Bag = ids.iter().map(|&id| (id, 1)).collect();
        paragraph_vector_with(concepts, &bag, &cfg)
    };
    let sim = |v: Option<HyperVector10k>, actual: &HyperVector10k| v.map_or(0.5, |v| v.similarity(actual));
    let frequent = idf.most_frequent(top_k);
    let frequent_vec = bag_vec(&frequent);
    let n = cleanup.items.len().max(1) as u64;
    let mut out = Vec::new();
    let mut step = 0u64;
    for seq in sequences {
        for t in 1..seq.vectors.len() {
            step += 1;
            let actual = &seq.vectors[t];
            let current = &seq.bags[t - 1];
            let mut preds = Vec::with_capacity(NAMES.len());
            let neuron_scores = fitted.neurons.transition_scores(&ctx, cleanup, current);
            let count_scores = fitted.counts.transition_scores(current, idf, COUNTS_READOUT);
            for (scores, w) in [(&neuron_scores, fitted.carry_neurons), (&count_scores, fitted.carry_counts)] {
                let (ids, v) = carry::predict(concepts, current, idf, scores, w, top_k);
                preds.push(Pred { ids, sim: sim(v, actual) });
            }
            let random: Vec<u64> =
                (0..top_k as u64).map(|i| cleanup.items[(splitmix(seed ^ (step << 8) ^ i) % n) as usize].0).collect();
            let random_sim = sim(bag_vec(&random), actual);
            preds.push(Pred { ids: random, sim: random_sim });
            preds.push(Pred { ids: frequent.clone(), sim: sim(frequent_vec, actual) });
            let prev: Vec<u64> = current.iter().map(|c| c.0).collect();
            preds.push(Pred { ids: prev.clone(), sim: seq.vectors[t - 1].similarity(actual) });
            let mut prev_top = prev.clone();
            prev_top.sort_by(|a, b| idf.weight(*b).total_cmp(&idf.weight(*a)).then(a.cmp(b)));
            prev_top.truncate(top_k);
            let prev_top_sim = sim(bag_vec(&prev_top), actual);
            preds.push(Pred { ids: prev_top, sim: prev_top_sim });
            out.push(Item {
                book: seq.book,
                index: seq.indices[t],
                previous_index: seq.indices[t - 1],
                actual: seq.bags[t].iter().map(|c| c.0).collect(),
                previous: prev,
                preds,
            });
        }
    }
    out
}

/// Mean and standard error.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MeanSe {
    pub n: usize,
    pub mean: f64,
    pub se: f64,
}

impl MeanSe {
    pub fn of(xs: impl Iterator<Item = f64>) -> Self {
        let mut p = Paired::default();
        for x in xs {
            p.add(x);
        }
        Self { n: p.n, mean: p.mean(), se: p.std_err() }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct PredictorSummary {
    pub name: &'static str,
    pub similarity: MeanSe,
    /// recall@K (repeat-previous uses its K highest-IDF concepts).
    pub recall: MeanSe,
    /// recall@K on the next paragraph's concepts that were not in the current one.
    pub new_recall: MeanSe,
    /// Paired similarity difference: the neuron model minus this predictor.
    pub model_minus: MeanSe,
}

fn recall(pred: &[u64], actual: &[u64]) -> f64 {
    if actual.is_empty() {
        return 0.0;
    }
    actual.iter().filter(|a| pred.contains(a)).count() as f64 / actual.len() as f64
}

pub fn summarize(items: &[Item], top_k: usize) -> Vec<PredictorSummary> {
    let k_ids = |it: &Item, p: usize| -> Vec<u64> {
        let src = if p == PREVIOUS { PREVIOUS_TOP } else { p };
        it.preds[src].ids.iter().take(top_k).copied().collect()
    };
    (0..NAMES.len())
        .map(|p| PredictorSummary {
            name: NAMES[p],
            similarity: MeanSe::of(items.iter().map(|it| f64::from(it.preds[p].sim))),
            recall: MeanSe::of(items.iter().map(|it| recall(&k_ids(it, p), &it.actual))),
            new_recall: MeanSe::of(items.iter().filter_map(|it| {
                let new: Vec<u64> = it.actual.iter().filter(|a| !it.previous.contains(a)).copied().collect();
                (!new.is_empty()).then(|| recall(&k_ids(it, p), &new))
            })),
            model_minus: MeanSe::of(items.iter().map(|it| f64::from(it.preds[MODEL].sim) - f64::from(it.preds[p].sim))),
        })
        .collect()
}
