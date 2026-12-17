//! Paragraph hypervectors from a concept bag.
//!
//! A paragraph's vector is the weighted majority bundle of its distinct concepts' vectors
//! (atomic or random-indexed), optionally adding each concept's strongest graph neighbours
//! at encode time, and optionally weighting each concept by its IDF.

use hdc_math::{HyperVector10k, WeightedBundle};

use super::idf::ConceptIdf;
use super::memory::{ConceptMemory, VectorKind};

/// Integer resolution of IDF weights.
const SCALE: f32 = 100.0;

#[derive(Clone, Copy, Debug)]
pub struct VectorConfig<'a> {
    pub kind: VectorKind,
    /// Strongest excitatory graph neighbours added per concept at encode time (0 = none).
    pub neighbours: usize,
    /// Down-weights common concepts when set.
    pub idf: Option<&'a ConceptIdf>,
}

impl VectorConfig<'_> {
    /// Atomic vectors plus 3 graph neighbours, no IDF: the phase 2 behaviour.
    pub const ATOMIC_NEIGHBOURS: Self = Self { kind: VectorKind::Atomic, neighbours: 3, idf: None };
}

/// The paragraph's hypervector, or `None` when no concept has a vector of the requested kind
/// (or every concept has zero IDF weight).
pub fn paragraph_vector_with(
    memory: &ConceptMemory,
    concepts: &[(u64, u16)],
    cfg: &VectorConfig<'_>,
) -> Option<HyperVector10k> {
    let mut acc = Box::new(WeightedBundle::new());
    for (id, _) in concepts {
        let weight = cfg.idf.map_or(SCALE, |idf| idf.weight(*id) * SCALE).round() as i32;
        if weight <= 0 {
            continue;
        }
        let Some(v) = memory.vector_of(*id, cfg.kind) else { continue };
        acc.add(v, weight);
        for (n, _) in memory.neighbours(*id, cfg.neighbours) {
            if let Some(nv) = memory.vector_of(n, cfg.kind) {
                acc.add(nv, weight);
            }
        }
    }
    (acc.operands() > 0).then(|| acc.finish())
}

/// Phase 2 default (atomic vectors, 3 neighbours, no IDF).
pub fn paragraph_vector(memory: &ConceptMemory, concepts: &[(u64, u16)]) -> Option<HyperVector10k> {
    paragraph_vector_with(memory, concepts, &VectorConfig::ATOMIC_NEIGHBOURS)
}
