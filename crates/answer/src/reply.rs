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
