//! Recall cascade (Hot -> Warm -> Cold) and the spiking dynamics that move memories between
//! tiers: leaky integrate-and-fire potentials, firing into Hot, and Hebbian/STDP association
//! synapses between memories that fire together.

use std::collections::HashMap;
use std::time::Instant;

use crate::{MemoryStore, WarmMemory, text};

/// Below this similarity nothing is returned: the store says it doesn't know rather than guess.
/// Unrelated memories sit at 0.50 +/- 0.005 (10,240-bit vectors), so 0.53 is ~6 sigma.
pub const MATCH_THRESHOLD: f32 = 0.53;
/// A match at or above this counts as confident; enough confident matches end the cascade early.
pub const STRONG_THRESHOLD: f32 = 0.58;
pub const DECAY: f32 = 0.85;
pub const FIRING_THRESHOLD: f32 = 1.0;
pub const RESET_POTENTIAL: f32 = 0.3;
/// Current injected per unit of similarity above chance: sim 0.60 -> 1.0 (fires at once).
pub const CURRENT_GAIN: f32 = 10.0;
pub const SYNAPTIC_GAIN: f32 = 1.0;
pub const HEBB_LTP: f32 = 0.35;
pub const MAX_WEIGHT: f32 = 2.0;
/// Ticks within which two firings count as related (STDP window).
pub const STDP_WINDOW: u64 = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tier {
    Hot,
    Warm,
    Cold,
    /// Not matched by the query: fired through a learned association synapse.
    Association,
}

impl Tier {
    pub fn as_str(self) -> &'static str {
        match self {
            Tier::Hot => "hot",
            Tier::Warm => "warm",
            Tier::Cold => "cold",
            Tier::Association => "association",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Hit {
    pub id: u64,
    pub text: String,
    pub similarity: f32,
    pub tier: Tier,
    pub confident: bool,
    /// For `Tier::Association`: the recalled memory whose synapse fired this one.
    pub via: Option<u64>,
}

#[derive(Debug, Default)]
pub struct RecallReport {
    pub hits: Vec<Hit>,
    pub tiers_searched: Vec<Tier>,
    pub vectors_compared: usize,
    pub micros: u128,
}

impl MemoryStore {
    /// Looks up `query`, Hot first, then Warm, then Cold, stopping early once `limit`
    /// confident matches are found (unless `exhaustive`). Recalling a memory strengthens it.
    pub fn recall(&mut self, query: &str, limit: usize, exhaustive: bool) -> RecallReport {
        self.decay_tick();
        let mut report = RecallReport::default();
        let Some(q) = text::encode(query) else { return report };
        let start = Instant::now();
        let limit = limit.max(1);
        let mut found: HashMap<u64, (f32, crate::Tier)> = HashMap::new();
        let enough = |f: &HashMap<u64, (f32, Tier)>| {
            !exhaustive && f.values().filter(|(s, _)| *s >= STRONG_THRESHOLD).count() >= limit
        };

        report.tiers_searched.push(Tier::Hot);
        for (id, v, _, _) in self.hot.iter_active_with_vectors() {
            report.vectors_compared += 1;
            let s = q.similarity(v);
            if s >= MATCH_THRESHOLD && self.texts.contains_key(&id) {
                found.insert(id, (s, Tier::Hot));
            }
        }
        if !enough(&found) {
            report.tiers_searched.push(Tier::Warm);
            for (&id, w) in &self.warm {
                if found.contains_key(&id) || self.hot.contains_concept(id) {
                    continue; // already scored in Hot
                }
                report.vectors_compared += 1;
                let s = q.similarity(&w.vector);
                if s >= MATCH_THRESHOLD && self.texts.contains_key(&id) {
                    found.insert(id, (s, Tier::Warm));
                }
            }
        }
        if !enough(&found) && let Some(cold) = &self.cold {
            report.tiers_searched.push(Tier::Cold);
            let metas = cold.mmap.metas();
            for (idx, v) in cold.mmap.vectors().iter().enumerate() {
                let id = metas[idx].concept_id;
                if found.contains_key(&id) || self.warm.contains_key(&id) || self.hot.contains_concept(id) {
                    continue; // already scored in a hotter tier
                }
                report.vectors_compared += 1;
                let s = q.similarity(v);
                if s >= MATCH_THRESHOLD && self.texts.contains_key(&id) {
                    found.insert(id, (s, Tier::Cold));
                }
            }
        }
        report.micros = start.elapsed().as_micros();

        let mut ranked: Vec<(u64, f32, Tier)> = found.into_iter().map(|(id, (s, t))| (id, s, t)).collect();
        ranked.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
        ranked.truncate(limit);

        for &(id, s, _) in &ranked {
            self.inject(id, (s - 0.5) * CURRENT_GAIN);
        }
        let driven: Vec<u64> = ranked.iter().map(|r| r.0).collect();
        let fired = self.fire_ready(&driven);
        for &(id, s, tier) in &ranked {
            report.hits.push(self.hit(id, s, tier, None));
        }
        for (id, via) in fired {
            if let Some(via) = via
                && !report.hits.iter().any(|h| h.id == id)
            {
                let s = self.vector_of(id).map_or(0.5, |v| q.similarity(&v));
                report.hits.push(self.hit(id, s, Tier::Association, Some(via)));
            }
        }
        report
    }

    fn hit(&self, id: u64, similarity: f32, tier: Tier, via: Option<u64>) -> Hit {
        Hit {
            id,
            text: self.text_of(id).unwrap_or_default().to_string(),
            similarity,
            tier,
            confident: similarity >= STRONG_THRESHOLD,
            via,
        }
    }

    /// One LIF step: every Warm and Hot potential leaks. Quiet, consolidated memories fall
    /// back to Cold (they leave RAM; their vector is still on disk).
    pub(crate) fn decay_tick(&mut self) {
        self.tick += 1;
        self.hot.decay(DECAY);
        for w in self.warm.values_mut() {
            w.potential *= DECAY;
        }
        self.warm.retain(|_, w| w.fresh || w.potential >= 0.02);
    }

    /// Adds `current` to a memory's potential, pulling it into Warm (with its Cold synapses).
    pub(crate) fn inject(&mut self, id: u64, current: f32) {
        if !self.warm.contains_key(&id) {
            let Some(vector) = self.vector_of(id) else { return };
            self.warm.insert(id, WarmMemory { vector, potential: 0.0, last_driven_tick: 0, fresh: false });
            if let Some(cold) = &self.cold {
                for (post, w) in cold.edges_of(id) {
                    self.synapses.entry((id, post)).or_insert(w);
                }
            }
        }
        if let Some(w) = self.warm.get_mut(&id) {
            w.potential = (w.potential + current).max(0.0);
        }
    }

    /// Fires every Warm memory at threshold: promote to Hot and pass current along outgoing
    /// synapses (up to two more hops). Memories in `driven` were asked for directly (recalled or
    /// just remembered); only those learn: a Hebbian/STDP step links them with other driven
    /// memories that fired within the window. Memories fired *through* a synapse never
    /// strengthen it, which keeps associations from feeding themselves.
    /// Returns `(fired id, Some(source))` for memories fired by a synapse.
    pub(crate) fn fire_ready(&mut self, driven: &[u64]) -> Vec<(u64, Option<u64>)> {
        let mut fired_all = Vec::new();
        let mut cause: HashMap<u64, u64> = HashMap::new();
        for _hop in 0..3 {
            let ready: Vec<u64> = self
                .warm
                .iter()
                .filter(|(_, w)| w.potential >= FIRING_THRESHOLD)
                .map(|(&id, _)| id)
                .collect();
            if ready.is_empty() {
                break;
            }
            for &id in &ready {
                self.fire(id, driven.contains(&id) && !cause.contains_key(&id));
                fired_all.push((id, cause.get(&id).copied()));
            }
            for &id in &ready {
                let out: Vec<(u64, f32)> = self
                    .synapses
                    .iter()
                    .filter(|((pre, _), _)| *pre == id)
                    .map(|((_, post), w)| (*post, *w))
                    .collect();
                for (post, w) in out {
                    if self.texts.contains_key(&post) {
                        cause.entry(post).or_insert(id);
                        self.inject(post, w * SYNAPTIC_GAIN);
                    }
                }
            }
        }
        fired_all
    }

    fn fire(&mut self, id: u64, driven: bool) {
        let tick = self.tick;
        if driven {
            let recent: Vec<u64> = self
                .warm
                .iter()
                .filter(|(o, w)| **o != id && w.last_driven_tick > 0 && tick - w.last_driven_tick <= STDP_WINDOW)
                .map(|(&o, _)| o)
                .collect();
            for other in recent {
                for key in [(other, id), (id, other)] {
                    let w = self.synapses.entry(key).or_insert(0.0);
                    *w = (*w + HEBB_LTP).min(MAX_WEIGHT);
                }
            }
        }
        if let Some(w) = self.warm.get_mut(&id) {
            let pot = w.potential;
            w.potential = RESET_POTENTIAL;
            if driven {
                w.last_driven_tick = tick;
            }
            let v = w.vector;
            self.hot.promote(id, v, pot, tick);
        }
    }
}
