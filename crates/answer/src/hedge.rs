//! Property hedging (DECISIONS 2026-12-21): "can be" unless every property fact is strong.

use crate::{Config, Fact, Intent, Templates};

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

/// Whether the reply to `intent` says that it isn't sure: "can be", or more than one cause.
pub fn unsure(intent: &Intent, facts: &[Fact], cfg: &Config) -> bool {
    use storage_mmap::Relation::{HasProperty, IsA};
    match intent {
        Intent::Why(_) => facts.iter().filter(|f| f.text.is_some()).count() > 1,
        Intent::IsProperty(..) if facts.iter().any(|f| f.relation == IsA) => false,
        _ => hedged(facts, cfg) && facts.iter().any(|f| f.relation == HasProperty && f.text.is_none()),
    }
}

/// "I don't know", or for "is X Y?" with no fact linking them "not that I know of": not
/// knowing of one is not a no (DECISIONS 2026-12-21).
pub fn dont_know(t: &Templates, intent: &Intent) -> String {
    match intent {
        Intent::IsProperty(x, y) => t.say("none_known", &[("fact", &format!("{x} is {y}"))]),
        Intent::WhatIs(x) => t.say("unknown_what", &[("x", x)]),
        _ => t.say("unknown", &[]),
    }
}
