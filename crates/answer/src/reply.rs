//! What a turn gives back.

use crate::{Fact, Intent};

/// Where the last answer came from, for "where did you learn that?".
#[derive(Clone, Debug, PartialEq)]
pub enum Credit {
    Nothing,
    Sources(Vec<String>),
    /// Where the remembered record came from ("told by user on 2026-12-19 (record 3)").
    Personal(String),
    /// Worked out here, from no source: the template that says how.
    Own(&'static str),
    NoFacts,
}

/// Whether a reply states facts or says it doesn't know.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tier {
    Plain,
    /// No direct fact: the answer comes hedged from an IsA parent (see `inherit`).
    Inherited,
    DontKnow,
    /// Asked back what was meant.
    Asked,
    /// Someone may be in danger: the crisis line (see `crisis`).
    Crisis,
    /// Asked about a group stereotype the fairness check holds back: "that's a stereotype, not a fact".
    Stereotype,
}

#[derive(Clone, Debug)]
pub struct Reply {
    pub text: String,
    pub facts: Vec<Fact>,
    pub intent: Intent,
    pub tier: Tier,
}

/// "What is X?" says what X is before what it can do: the facts [`crate::select`] shows, after
/// the kinds it has, when the best of them is something else.
pub(crate) fn kind_first(ranked: &[crate::Fact], cfg: &crate::Config) -> (Vec<crate::Fact>, Tier) {
    let is_a = |f: &crate::Fact| f.relation == storage_mmap::Relation::IsA && !f.incoming;
    let (first, tier) = crate::select(ranked, cfg);
    let (mut shown, kind) = crate::select(&ranked.iter().filter(|f| is_a(f)).cloned().collect::<Vec<_>>(), cfg);
    if first.first().is_none_or(is_a) || kind == Tier::DontKnow {
        return (first, tier);
    }
    shown.extend(first.into_iter().take(1));
    (shown, kind)
}
