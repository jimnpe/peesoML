mod personal;
mod tiers;

use hdc_math::HyperVector10k;
use storage_mmap::HdcMmap;

pub use tiers::{
    HOT_SLOTS, HOT_VECTOR_BYTES, HotRingBuffer, PlasticBridge, PlasticSynapse, WarmNode,
    WarmOverlay,
};

/// 3-tier LIF + STDP execution kernel operating across Cold `.hdc` mmap, Warm overlay,
/// and the 80 KiB Hot ring buffer.
pub struct SnnKernel {
    pub hot: HotRingBuffer,
    pub warm: WarmOverlay,
    pub current_tick: u64,
    pub decay_factor: f32,
    pub firing_threshold: f32,
    pub reset_potential: f32,
    pub cold_match_threshold: f32,
    pub stdp_ltp_rate: f32,
    pub stdp_ltd_rate: f32,
    pub stdp_window: u64,
    pub synaptic_gain: f32,
    pub trace_enabled: bool,
    pub(crate) stimulate_calls_since_tick: usize,
    pub(crate) had_cold_match_since_tick: bool,
    trace_log: Vec<String>,
}

impl SnnKernel {
    pub fn new(trace_enabled: bool) -> Self {
        Self {
            hot: HotRingBuffer::new(),
            warm: WarmOverlay::default(),
            current_tick: 0,
            decay_factor: 0.85,
            firing_threshold: 0.80,
            reset_potential: 0.1,
            cold_match_threshold: 0.58,
            stdp_ltp_rate: 0.15,
            stdp_ltd_rate: 0.10,
            stdp_window: 5,
            synaptic_gain: 0.59,
            trace_enabled,
            stimulate_calls_since_tick: 0,
            had_cold_match_since_tick: false,
            trace_log: Vec::new(),
        }
    }

    pub fn from_env_args() -> Self {
        Self::new(std::env::args().any(|arg| arg == "--trace"))
    }

    pub(crate) fn log_trace(&mut self, msg: String) {
        if self.trace_enabled {
            let line = format!("[TRACE tick={}] {msg}", self.current_tick);
            eprintln!("{line}");
            self.trace_log.push(line);
        }
    }

    pub fn trace_logs(&self) -> &[String] {
        &self.trace_log
    }

    pub(crate) fn ensure_warm_node(
        &mut self,
        concept_id: u64,
        cold_idx: usize,
        base_potential: f32,
    ) -> usize {
        if let Some(pos) = self.warm.nodes.iter().position(|n| n.concept_id == concept_id) {
            return pos;
        }
        self.warm.nodes.push(WarmNode {
            concept_id,
            cold_idx,
            potential: base_potential,
            last_spike_tick: 0,
        });
        let idx = self.warm.nodes.len() - 1;
        self.log_trace(format!("PROMOTE_WARM concept={concept_id} cold_idx={cold_idx}"));
        idx
    }

    pub(crate) fn register_cold_edges(&mut self, pre_concept: u64, cold_idx: usize, cold: &HdcMmap) {
        let metas = cold.metas();
        for edge in cold.edges_for_node(cold_idx) {
            if let Some(target_meta) = metas.get(edge.target_idx as usize) {
                let exists = self.warm.synapses.iter().any(|s| {
                    s.pre_concept == pre_concept && s.post_concept == target_meta.concept_id
                });
                if !exists {
                    self.warm.synapses.push(PlasticSynapse {
                        pre_concept,
                        post_concept: target_meta.concept_id,
                        weight: f32::from(edge.weight_q15) / 32_768.0,
                        plastic: edge.plasticity_flags != 0,
                    });
                }
            }
        }
    }

    /// Scans zero-copy Cold `.hdc` vectors against `query` and injects current into Warm.
    pub fn stimulate(&mut self, query: &HyperVector10k, cold: &HdcMmap) -> usize {
        self.stimulate_calls_since_tick += 1;
        let vectors = cold.vectors();
        let metas = cold.metas();
        let mut matched = 0usize;
        for (idx, vec) in vectors.iter().enumerate() {
            let sim = query.similarity(vec);
            if sim >= self.cold_match_threshold {
                let meta = &metas[idx];
                self.log_trace(format!(
                    "COLD_MATCH concept={} idx={idx} sim={sim:.4}",
                    meta.concept_id
                ));
                let warm_idx = self.ensure_warm_node(meta.concept_id, idx, meta.base_potential);
                self.warm.nodes[warm_idx].potential = meta.base_potential + sim * 1.18;
                self.register_cold_edges(meta.concept_id, idx, cold);
                matched += 1;
            }
        }
        if matched > 0 {
            self.had_cold_match_since_tick = true;
        }
        matched
    }

    pub fn tick(&mut self, cold: &HdcMmap) -> usize {
        self.tick_multi(&[cold])
    }

    /// Advances one LIF tick across Cold `.hdc` mmaps with Warm-state attentional momentum.
    pub fn tick_multi(&mut self, colds: &[&HdcMmap]) -> usize {
        self.current_tick += 1;
        self.hot.decay(self.decay_factor);
        let nudged = if self.stimulate_calls_since_tick > 0 && !self.had_cold_match_since_tick {
            self.boost_warm_momentum().is_some()
        } else {
            false
        };
        if !nudged {
            for node in &mut self.warm.nodes {
                node.potential *= self.decay_factor;
            }
        }
        self.stimulate_calls_since_tick = 0;
        self.had_cold_match_since_tick = false;

        let mut spiked = Vec::new();
        for node in &mut self.warm.nodes {
            if node.potential >= self.firing_threshold {
                let firing_pot = node.potential;
                node.potential = self.reset_potential;
                node.last_spike_tick = self.current_tick;
                spiked.push((node.concept_id, node.cold_idx, firing_pot));
            }
        }
        for &(concept_id, cold_idx, firing_pot) in &spiked {
            self.log_trace(format!("SPIKE concept={concept_id} potential={firing_pot:.3}"));
            let vec = Self::find_cold_vector(colds, concept_id, cold_idx)
                .or_else(|| self.find_personal_vector(concept_id));
            if let Some(v) = vec {
                let evicted = self.hot.promote(concept_id, v, firing_pot, self.current_tick);
                self.log_trace(format!("PROMOTE_HOT concept={concept_id} evicted={evicted:?}"));
            }
            let outgoing: Vec<(u64, f32)> = self
                .warm
                .synapses
                .iter()
                .filter(|s| s.pre_concept == concept_id)
                .map(|s| (s.post_concept, s.weight))
                .collect();
            for (post_concept, weight) in outgoing {
                if let Some((cold, target_idx, base_pot)) = Self::find_cold_meta(colds, post_concept) {
                    let w_idx = self.ensure_warm_node(post_concept, target_idx, base_pot);
                    self.register_cold_edges(post_concept, target_idx, cold);
                    // Negative (inhibitory) synapses hyperpolarize the target, floored at 0.
                    let pot = &mut self.warm.nodes[w_idx].potential;
                    *pot = (*pot + weight * self.synaptic_gain).max(0.0);
                }
            }
            self.apply_stdp_for_spike(concept_id);
        }
        spiked.len()
    }

    fn apply_stdp_for_spike(&mut self, spiking_concept: u64) {
        let mut updates = Vec::new();
        for (syn_idx, syn) in self.warm.synapses.iter().enumerate() {
            if syn.post_concept == spiking_concept
                && let Some(pre) = self.warm.nodes.iter().find(|n| n.concept_id == syn.pre_concept)
                && pre.last_spike_tick > 0
                && pre.last_spike_tick < self.current_tick
                && self.current_tick - pre.last_spike_tick <= self.stdp_window
            {
                updates.push((syn_idx, (syn.weight + self.stdp_ltp_rate).min(2.0), "LTP"));
            } else if syn.pre_concept == spiking_concept
                && let Some(post) = self.warm.nodes.iter().find(|n| n.concept_id == syn.post_concept)
                && post.last_spike_tick > 0
                && post.last_spike_tick < self.current_tick
                && self.current_tick - post.last_spike_tick <= self.stdp_window
            {
                updates.push((syn_idx, (syn.weight - self.stdp_ltd_rate).max(-1.0), "LTD"));
            }
        }
        for (syn_idx, new_weight, kind) in updates {
            let pre = self.warm.synapses[syn_idx].pre_concept;
            let post = self.warm.synapses[syn_idx].post_concept;
            let old = self.warm.synapses[syn_idx].weight;
            self.warm.synapses[syn_idx].weight = new_weight;
            self.log_trace(format!("STDP {kind} {pre}->{post} {old:.3}->{new_weight:.3}"));
        }
    }

    pub fn synapse_weight(&self, pre_concept: u64, post_concept: u64) -> Option<f32> {
        self.warm.synapses.iter()
            .find(|s| s.pre_concept == pre_concept && s.post_concept == post_concept)
            .map(|s| s.weight)
    }

    pub fn warm_potential(&self, concept_id: u64) -> Option<f32> {
        self.warm.nodes.iter().find(|n| n.concept_id == concept_id).map(|n| n.potential)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use storage_mmap::{NodeMeta, SynapseEdge, write_hdc_file};

    fn meta(id: u64, edge_start: u32, edge_len: u16, base_potential: f32) -> NodeMeta {
        NodeMeta {
            concept_id: id, edge_start, edge_len, flags: 0, base_potential,
            base_salience_q16: 6_554, plasticity_flags: 0, tag: 0, last_spike_tick: 0,
        }
    }

    #[test]
    fn test_hot_ring_buffer_eviction() {
        let mut hot = HotRingBuffer::new();
        for id in 0..65u64 {
            hot.promote(id, HyperVector10k::from_seed(id + 1), 1.0, id + 1);
        }
        assert_eq!(hot.active_count(), 64);
        assert!(!hot.contains_concept(0));
        assert!(hot.contains_concept(64));
    }

    #[test]
    fn test_lif_decay_promotion_and_stdp_ltp_ltd() {
        let path = std::env::temp_dir().join("peesoml_snn_kernel_test.hdc");
        let v1 = HyperVector10k::from_label("pre_concept");
        let v2 = HyperVector10k::from_label("post_concept");
        let metas = [meta(1, 0, 1, 0.0), meta(2, 1, 0, 0.5)];
        let edges = [SynapseEdge { target_idx: 1, weight_q15: 24_576, delay_ticks: 1, plasticity_flags: 0 }];
        write_hdc_file(&path, &[v1, v2], &metas, &edges).unwrap();
        let cold = HdcMmap::open(&path).unwrap();

        let mut kernel = SnnKernel::new(true);
        assert_eq!(kernel.stimulate(&v1, &cold), 1);
        assert_eq!(kernel.tick(&cold), 1);
        assert!(kernel.hot.contains_concept(1));
        assert_eq!(kernel.tick(&cold), 1);
        assert!(kernel.hot.contains_concept(2));
        let after_ltp = kernel.synapse_weight(1, 2).unwrap();
        assert!(after_ltp > 0.75);

        let p_before = kernel.warm_potential(2).unwrap();
        assert_eq!(kernel.tick(&cold), 0);
        assert!((kernel.warm_potential(2).unwrap() - p_before * 0.85).abs() < 1e-5);
        kernel.stimulate(&v1, &cold);
        assert_eq!(kernel.tick(&cold), 1);
        assert!(kernel.synapse_weight(1, 2).unwrap() < after_ltp);

        let logs = kernel.trace_logs().join("\n");
        assert!(logs.contains("STDP LTP") && logs.contains("STDP LTD"));
        let _ = std::fs::remove_file(&path);
    }
}
