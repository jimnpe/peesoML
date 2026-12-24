//! What a turn gives back.

use crate::{Fact, Intent, Tier};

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

#[derive(Clone, Debug)]
pub struct Reply {
    pub text: String,
    pub facts: Vec<Fact>,
    pub intent: Intent,
    pub tier: Tier,
}
