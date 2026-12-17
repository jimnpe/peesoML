//! Random indexing: similarity-preserving concept vectors built from a concept graph.
//!
//! Each concept keeps its atomic vector as a random ID. Every round, a concept's new vector
//! is the weighted majority of its own ID and its neighbours' vectors from the previous
//! round, each neighbour weighted by its share of the node's total edge strength. Inhibitory
//! edges vote against. After one round, concepts that share neighbours (fish → sea,
//! crab → sea) share bits; after two, so do concepts two hops apart.
//!
//! Similarity and relations are kept separate: neighbours are bundled *unbound* here, scaled
//! by a per-relation weight table. Role vectors ([`role_vector`]) are only for relational
//! queries, where an edge is represented as `role ⊗ target`.

use hdc_math::{HyperVector10k, WeightedBundle};
use storage_mmap::{Relation, SynapseEdge};

/// Integer resolution of the float weights fed to `WeightedBundle`.
const SCALE: f32 = 1_000.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct IndexingConfig {
    /// Propagation rounds (0 returns the atomic vectors unchanged).
    pub rounds: u32,
    /// Vote weight of the concept's own random ID.
    pub self_weight: f32,
    /// Total vote weight shared by the concept's neighbours.
    pub neighbour_weight: f32,
    /// Strongest edges (by |weight × relation weight|) considered per node.
    pub max_edges: usize,
    /// Multiplier per relation, indexed by `Relation::id()`.
    pub relation_weights: [f32; Relation::ALL.len()],
}

impl IndexingConfig {
    /// Default relation weights: taxonomy, location, parts and synonyms count fully; causal and
    /// functional links half; antonym-style links are left out of topic similarity; edges from
    /// v1 images (untyped) count fully, as before.
    pub const DEFAULT_RELATION_WEIGHTS: [f32; Relation::ALL.len()] = {
        let mut w = [0.5f32; Relation::ALL.len()];
        w[Relation::Untyped as usize] = 1.0;
        w[Relation::IsA as usize] = 1.0;
        w[Relation::RelatedTo as usize] = 1.0;
        w[Relation::AtLocation as usize] = 1.0;
        w[Relation::PartOf as usize] = 1.0;
        w[Relation::Synonym as usize] = 1.0;
        w[Relation::Antonym as usize] = 0.0;
        w[Relation::DistinctFrom as usize] = 0.0;
        w
    };

    /// Same weight for every relation (the untyped behaviour), for comparison.
    pub fn untyped(mut self) -> Self {
        self.relation_weights = [1.0; Relation::ALL.len()];
        self
    }

    fn edge_strength(&self, e: &SynapseEdge) -> f32 {
        f32::from(e.weight_q15) * self.relation_weights[e.relation() as usize]
    }
}

/// Seeded role vector for a relation (`from_label("peeso:role:<Name>")`). Bind it to a target
/// to represent a typed edge in relational queries; never used for topic similarity.
pub fn role_vector(relation: Relation) -> HyperVector10k {
    HyperVector10k::from_label(&format!("peeso:role:{}", relation.name()))
}

impl Default for IndexingConfig {
    fn default() -> Self {
        Self {
            rounds: 2,
            self_weight: 1.0,
            neighbour_weight: 1.0,
            max_edges: 32,
            relation_weights: Self::DEFAULT_RELATION_WEIGHTS,
        }
    }
}

/// Builds indexed vectors for `ids.len()` nodes. `edges_of(i)` returns node `i`'s outgoing
/// edges, whose `target_idx` index into `ids`. Memory: two vectors per node (previous and
/// current round), 2.5 KiB per node.
pub fn random_index<'a>(
    ids: &[HyperVector10k],
    edges_of: impl Fn(usize) -> &'a [SynapseEdge],
    cfg: &IndexingConfig,
) -> Vec<HyperVector10k> {
    let mut prev: Vec<HyperVector10k> = ids.to_vec();
    if cfg.rounds == 0 {
        return prev;
    }
    let self_w = (cfg.self_weight * SCALE).round() as i32;
    let mut acc = Box::new(WeightedBundle::new());
    let mut strongest: Vec<(f32, u32)> = Vec::new();
    for _ in 0..cfg.rounds {
        let mut next = Vec::with_capacity(ids.len());
        for (i, id) in ids.iter().enumerate() {
            strongest.clear();
            strongest.extend(
                edges_of(i)
                    .iter()
                    .filter(|e| (e.target_idx as usize) < ids.len())
                    .map(|e| (cfg.edge_strength(e), e.target_idx))
                    .filter(|(w, _)| *w != 0.0),
            );
            strongest.sort_by(|a, b| b.0.abs().total_cmp(&a.0.abs()).then(a.1.cmp(&b.1)));
            strongest.truncate(cfg.max_edges);
            let total: f32 = strongest.iter().map(|(w, _)| w.abs()).sum();
            acc.clear();
            acc.add(id, self_w);
            if total > 0.0 {
                for &(strength, target) in &strongest {
                    let w = (cfg.neighbour_weight * strength / total * SCALE).round() as i32;
                    acc.add(&prev[target as usize], w);
                }
            }
            // Ties are broken by a per-concept pseudo-random vector derived from its own ID; a
            // shared global tie-breaker would make every indexed vector share those bits.
            next.push(acc.finish_with_tie_breaker(&id.permute(1)));
        }
        prev = next;
    }
    prev
}

#[cfg(test)]
mod tests {
    use super::*;

    fn edge(target_idx: u32, weight_q15: i16) -> SynapseEdge {
        SynapseEdge { target_idx, weight_q15, delay_ticks: 1, plasticity_flags: 0 }
    }

    #[test]
    fn shared_neighbours_make_concepts_similar() {
        // 0 sea, 1 fish, 2 crab, 3 army, 4 soldier; fish/crab → sea, soldier → army.
        let ids: Vec<HyperVector10k> = (0..5).map(|i| HyperVector10k::from_seed(100 + i)).collect();
        let edges = [vec![], vec![edge(0, 20_000)], vec![edge(0, 20_000)], vec![], vec![edge(3, 20_000)]];
        let atomic = random_index(&ids, |i| &edges[i], &IndexingConfig { rounds: 0, ..Default::default() });
        assert_eq!(atomic, ids);
        let v = random_index(&ids, |i| &edges[i], &IndexingConfig::default());
        let (fish_crab, fish_soldier) = (v[1].similarity(&v[2]), v[1].similarity(&v[4]));
        assert!(fish_crab > 0.6 && fish_soldier < 0.56, "fish~crab {fish_crab:.3}, fish~soldier {fish_soldier:.3}");
        assert!(v[1].similarity(&ids[1]) > 0.7, "a concept stays close to its own ID");
    }

    #[test]
    fn relation_weights_scale_neighbours_and_roles_are_distinct() {
        // 1 → 0 is Causes, 2 → 0 is IsA. With Causes weighted 0, 1 ignores its neighbour.
        let ids: Vec<HyperVector10k> = (0..3).map(|i| HyperVector10k::from_seed(200 + i)).collect();
        let edges = [vec![], vec![edge(0, 20_000).with_relation(Relation::Causes)], vec![edge(0, 20_000).with_relation(Relation::IsA)]];
        let mut cfg = IndexingConfig::default();
        cfg.relation_weights[Relation::Causes as usize] = 0.0;
        let v = random_index(&ids, |i| &edges[i], &cfg);
        assert_eq!(v[1], ids[1].permute(0), "no weighted neighbours: only its own ID votes");
        assert!(v[2].similarity(&ids[0]) > 0.6);
        let roles: Vec<_> = Relation::ALL.iter().map(|r| role_vector(*r)).collect();
        assert!(roles[1].similarity(&roles[5]) < 0.55);
        assert_eq!(role_vector(Relation::Causes), roles[5]);
    }
}
