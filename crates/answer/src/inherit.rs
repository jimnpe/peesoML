//! One-hop inheritance: when no fact answers "what is X used for?" (or where X is, or what X
//! causes), X's IsA parents from its dominant sense are asked the same question, and their
//! facts are given hedged: "As a router, a modem is probably used for …". Both the IsA fact
//! and the parent's facts are credited. Only one hop; parents are the ones a "what is X?"
//! answer would show (same cut-offs), tried in that order.

use storage_mmap::Relation;

use crate::fact::Fact;
use crate::intent::Intent;
use crate::knowledge::Knowledge;
use crate::{Config, Tier, render, select, templates};

/// What inheritance found: X's IsA fact to the parent, and the parent's facts.
pub struct Inherited {
    pub parent: Fact,
    pub facts: Vec<Fact>,
}

/// The same question about another subject, and a question line for it (seed-pack matching
/// must see the parent's question, not X's).
fn ask_about(intent: &Intent, y: &str) -> Option<(Intent, String)> {
    Some(match intent {
        Intent::UsedFor(_) => (Intent::UsedFor(y.into()), format!("what is {y} used for?")),
        Intent::Where(_) => (Intent::Where(y.into()), format!("where is {y}?")),
        Intent::Effects(_) => (Intent::Effects(y.into()), format!("what does {y} cause?")),
        _ => return None,
    })
}

pub fn inherit(k: &Knowledge, cfg: &Config, intent: &Intent, line: &str) -> Option<Inherited> {
    let x = match intent {
        Intent::UsedFor(x) | Intent::Where(x) | Intent::Effects(x) => x,
        _ => return None,
    };
    let (parents, tier) = select(&k.candidates(&Intent::WhatIs(x.clone()), line), cfg);
    if tier == Tier::DontKnow {
        return None;
    }
    for p in parents.iter().filter(|f| f.relation == Relation::IsA && !f.incoming && f.text.is_none()) {
        let y = p.answer().to_string();
        let (q, q_line) = ask_about(intent, &y)?;
        let (facts, tier) = select(&k.candidates(&q, &q_line), cfg);
        let facts: Vec<Fact> = facts.into_iter().filter(|f| f.text.is_none() && !f.answer().eq_ignore_ascii_case(x)).collect();
        if tier == Tier::Plain && !facts.is_empty() {
            return Some(Inherited { parent: p.clone(), facts });
        }
    }
    None
}

/// "a" or "an" before a word (by its first letter).
pub fn article(word: &str) -> &'static str {
    if word.chars().next().is_some_and(|c| "aeiouAEIOU".contains(c)) { "an" } else { "a" }
}

impl crate::Answerer {
    /// "As a Y, X is probably used for Z." (template `inherit_<Relation>` of the parent's facts).
    pub(crate) fn hedged_text(&self, intent: &Intent, h: &Inherited) -> String {
        let x = render::subject(intent);
        let y = h.parent.answer();
        let list: Vec<String> = h.facts.iter().map(|f| f.answer().to_string()).collect();
        let name = format!("inherit_{}", h.facts[0].relation.name());
        self.templates.say(&name, &[("a", article(y)), ("y", y), ("x", x), ("list", &templates::join(&list))])
    }
}
