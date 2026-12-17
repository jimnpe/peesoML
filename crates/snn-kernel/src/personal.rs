use std::io;
use std::path::Path;

use hdc_math::HyperVector10k;
use storage_mmap::{
    HdcMmap, NodeFlags, NodeMeta, RESTING_SALIENCE_Q16, SUPERBLOCK_FLAG_PERSONAL_OVERLAY,
    SynapseEdge, write_hdc_file_with_flags,
};

use crate::{PlasticBridge, SnnKernel};

const BRIDGE_WEIGHT_SCALE: f32 = 8_192.0;

impl SnnKernel {
    pub(crate) fn find_cold_vector(
        colds: &[&HdcMmap],
        concept_id: u64,
        cold_idx: usize,
    ) -> Option<HyperVector10k> {
        for &cold in colds {
            if cold.metas().get(cold_idx).is_some_and(|m| m.concept_id == concept_id) {
                return cold.vectors().get(cold_idx).copied();
            }
        }
        for &cold in colds {
            if let Some(pos) = cold.metas().iter().position(|m| m.concept_id == concept_id) {
                return cold.vectors().get(pos).copied();
            }
        }
        None
    }

    pub(crate) fn find_cold_meta<'a>(
        colds: &'a [&'a HdcMmap],
        concept_id: u64,
    ) -> Option<(&'a HdcMmap, usize, f32)> {
        for &cold in colds {
            if let Some(pos) = cold.metas().iter().position(|m| m.concept_id == concept_id) {
                return Some((cold, pos, cold.metas()[pos].base_potential));
            }
        }
        None
    }

    pub(crate) fn find_personal_vector(&self, concept_id: u64) -> Option<HyperVector10k> {
        self.warm
            .bridges
            .iter()
            .find(|b| b.target_concept == concept_id || b.bridge_id == concept_id)
            .map(|b| b.query_vector)
    }

    /// Boosts the highest-potential primed Warm node (`0.60..firing_threshold`) by `+0.15`.
    pub fn boost_warm_momentum(&mut self) -> Option<(u64, f32)> {
        let mut best: Option<(usize, f32)> = None;
        for (idx, node) in self.warm.nodes.iter().enumerate() {
            if node.potential >= 0.60
                && node.potential < self.firing_threshold
                && best.is_none_or(|(_, pot)| node.potential > pot)
            {
                best = Some((idx, node.potential));
            }
        }
        let (idx, old_pot) = best?;
        self.warm.nodes[idx].potential += 0.15;
        let new_pot = self.warm.nodes[idx].potential;
        let cid = self.warm.nodes[idx].concept_id;
        self.log_trace(format!(
            "WARM_MOMENTUM concept={cid} potential={old_pot:.3}->{new_pot:.3}"
        ));
        Some((cid, new_pot))
    }

    /// Applies plastic bridges from the personal overlay matching `query` onto Warm/Hot nodes.
    pub fn apply_personal_bridges(&mut self, query: &HyperVector10k, base_cold: &HdcMmap) -> usize {
        self.apply_personal_bridges_multi(query, &[base_cold])
    }

    /// Applies plastic bridges matching `query` across Cold mmaps and standalone `PlasticPersonal` nodes.
    pub fn apply_personal_bridges_multi(
        &mut self,
        query: &HyperVector10k,
        colds: &[&HdcMmap],
    ) -> usize {
        let mut applied = 0usize;
        let matches: Vec<(u64, f32, f32)> = self
            .warm
            .bridges
            .iter()
            .filter_map(|bridge| {
                let sim = query.similarity(&bridge.query_vector);
                (sim >= self.cold_match_threshold).then_some((
                    bridge.target_concept,
                    sim,
                    bridge.weight,
                ))
            })
            .collect();

        for (target_concept, sim, weight) in matches {
            if let Some((cold, cold_idx, base_pot)) = Self::find_cold_meta(colds, target_concept) {
                let w_idx = self.ensure_warm_node(target_concept, cold_idx, base_pot);
                self.register_cold_edges(target_concept, cold_idx, cold);
                let delta = sim * weight;
                self.warm.nodes[w_idx].potential = (self.warm.nodes[w_idx].potential + delta).max(0.0);
                if let Some(slot) = self.hot.find_slot(target_concept) {
                    self.hot.potentials[slot] = (self.hot.potentials[slot] + delta).max(0.0);
                }
                self.log_trace(format!(
                    "PERSONAL_BRIDGE target={target_concept} sim={sim:.4} weight={weight:.3}"
                ));
                applied += 1;
            } else {
                let w_idx = self.ensure_warm_node(target_concept, usize::MAX, 0.10);
                let pot = (0.10 + sim * (1.12 + weight)).max(0.0);
                self.warm.nodes[w_idx].potential = self.warm.nodes[w_idx].potential.max(pot);
                self.had_cold_match_since_tick = true;
                self.log_trace(format!(
                    "PERSONAL_BRIDGE_STANDALONE target={target_concept} sim={sim:.4} weight={weight:.3}"
                ));
                applied += 1;
            }
        }
        applied
    }

    /// Fires a positive dopamine / STDP LTP reward spike (`1` = positive), strengthening or wiring
    /// a plastic bridge between `query_vector` and `target_concept`.
    pub fn reward_ltp(&mut self, query_vector: HyperVector10k, target_concept: u64) -> f32 {
        let new_weight = if let Some(bridge) = self.warm.bridges.iter_mut().find(|b| {
            b.target_concept == target_concept && query_vector.similarity(&b.query_vector) >= 0.70
        }) {
            bridge.weight = (bridge.weight + 0.45).min(2.0);
            bridge.weight
        } else {
            let bridge_id = (self.warm.bridges.len() as u64) + 1;
            let weight = 0.50;
            self.warm.bridges.push(PlasticBridge {
                bridge_id,
                query_vector,
                target_concept,
                weight,
            });
            weight
        };

        if let Some(slot) = self.hot.find_slot(target_concept) {
            self.hot.potentials[slot] += 0.45;
        }
        if let Some(node) = self
            .warm
            .nodes
            .iter_mut()
            .find(|n| n.concept_id == target_concept)
        {
            node.potential += 0.45;
        }

        self.log_trace(format!(
            "DOPAMINE_LTP target={target_concept} new_weight={new_weight:.3}"
        ));
        new_weight
    }

    /// Fires a negative STDP LTD penalty spike (`0` = negative), depressing the active synapse weight
    /// and evicting `target_concept` from Hot/Warm back to Cold.
    pub fn penalize_ltd(&mut self, query_vector: HyperVector10k, target_concept: u64) -> f32 {
        let new_weight = if let Some(bridge) = self.warm.bridges.iter_mut().find(|b| {
            b.target_concept == target_concept && query_vector.similarity(&b.query_vector) >= 0.70
        }) {
            bridge.weight = (bridge.weight - 0.85).max(-1.5);
            bridge.weight
        } else {
            let bridge_id = (self.warm.bridges.len() as u64) + 1;
            let weight = -0.85;
            self.warm.bridges.push(PlasticBridge {
                bridge_id,
                query_vector,
                target_concept,
                weight,
            });
            weight
        };

        self.hot.evict_concept(target_concept);
        self.warm.nodes.retain(|n| n.concept_id != target_concept);
        for syn in &mut self.warm.synapses {
            if syn.pre_concept == target_concept || syn.post_concept == target_concept {
                syn.weight = (syn.weight - 0.85).max(-1.5);
            }
        }

        self.log_trace(format!(
            "PENALTY_LTD target={target_concept} new_weight={new_weight:.3} EVICT_COLD"
        ));
        new_weight
    }

    /// Persists the Warm plastic bridge overlay to a 4 KB-aligned `personal.hdc` file.
    pub fn save_personal_hdc(&self, path: &Path) -> io::Result<()> {
        let mut vectors = Vec::with_capacity(self.warm.bridges.len());
        let mut metas = Vec::with_capacity(self.warm.bridges.len());
        let mut edges = Vec::with_capacity(self.warm.bridges.len());

        for (idx, bridge) in self.warm.bridges.iter().enumerate() {
            vectors.push(bridge.query_vector);
            metas.push(NodeMeta {
                concept_id: bridge.target_concept,
                edge_start: idx as u32,
                edge_len: 1,
                flags: NodeFlags::PlasticPersonal as u16,
                base_potential: bridge.weight,
                base_salience_q16: RESTING_SALIENCE_Q16,
                plasticity_flags: 1,
                tag: 0,
                last_spike_tick: bridge.bridge_id,
            });
            edges.push(SynapseEdge {
                target_idx: bridge.target_concept as u32,
                weight_q15: (bridge.weight.clamp(-3.9, 3.9) * BRIDGE_WEIGHT_SCALE).round() as i16,
                delay_ticks: 1,
                plasticity_flags: 1,
            });
        }

        write_hdc_file_with_flags(
            path,
            SUPERBLOCK_FLAG_PERSONAL_OVERLAY,
            &vectors,
            &metas,
            &edges,
        )
    }

    /// Loads plastic bridge synapses from a zero-copy mapped `personal.hdc` overlay.
    pub fn load_personal_hdc(&mut self, mmap: &HdcMmap) {
        self.warm.bridges.clear();
        let vectors = mmap.vectors();
        let metas = mmap.metas();
        let edges = mmap.edges();
        let count = vectors.len().min(metas.len()).min(edges.len());

        for i in 0..count {
            self.warm.bridges.push(PlasticBridge {
                bridge_id: metas[i].last_spike_tick,
                query_vector: vectors[i],
                target_concept: metas[i].concept_id,
                weight: f32::from(edges[i].weight_q15) / BRIDGE_WEIGHT_SCALE,
            });
        }
    }

    /// Returns the active resonance potential of `concept_id` across Hot and Warm tiers.
    pub fn concept_resonance(&self, concept_id: u64) -> f32 {
        if let Some(slot) = self.hot.find_slot(concept_id) {
            return self.hot.potentials[slot];
        }
        self.warm_potential(concept_id).unwrap_or(0.0)
    }
}
