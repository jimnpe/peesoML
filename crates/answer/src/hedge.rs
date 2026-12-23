//! Property hedging (DECISIONS 2026-12-21): "can be" unless every property fact is strong.

use crate::{Config, Fact};

/// The dev-chosen strong-fact weight (see [`Config::strong`]).
pub const STRONG: f32 = f32::INFINITY;

/// Whether a fact is strong enough to be said without "can be".
pub fn strong(f: &Fact, cfg: &Config) -> bool {
    f.sources >= 2 || f.weight >= cfg.strong
}

/// Whether a HasProperty answer hedges: some fact of that relation is not strong.
pub fn hedged(facts: &[Fact], cfg: &Config) -> bool {
    facts.iter().any(|f| f.relation == storage_mmap::Relation::HasProperty && !strong(f, cfg))
}
