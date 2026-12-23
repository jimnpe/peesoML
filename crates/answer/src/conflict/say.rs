//! What a reply says about a conflict: that sources disagree, or that the opposite holds too.

use storage_mmap::Relation;

use super::{Conflicts, Kind};
use crate::fact::Fact;
use crate::intent::Intent;
use crate::templates::{Templates, join};

impl Conflicts {
    /// The reply when a fact in `text` is disputed by evidence as good or better: both sides, and
    /// which one has more behind it. `None`: say `text` as it is.
    pub fn note(&self, t: &Templates, intent: &Intent, facts: &[Fact], text: &str) -> Option<String> {
        let best = facts.first().filter(|_| !self.all.is_empty())?;
        if let Some((other, false)) = self.against(best, Kind::Negative) {
            let mut sources = best.credits.clone();
            if !sources.contains(&other.credits) {
                sources.push(other.credits.clone());
            }
            let name = if best.relation == Relation::CapableOf { "disagree_can" } else { "disagree_is" };
            return Some(t.say(name, &[("x", &best.from), ("y", &best.to), ("sources", &join(&sources))]));
        }
        if let Some((f, stronger)) = facts.iter().find_map(|f| self.against(f, Kind::SynonymAntonym).map(|a| (f, a.1))) {
            let name = match (f.relation == Relation::Antonym, stronger) {
                (true, false) => "disagree_same",
                (true, true) => "disagree_same_stronger",
                (false, false) => "disagree_opposite",
                (false, true) => "disagree_opposite_stronger",
            };
            return Some(format!("{text} {}", t.say(name, &[("y", f.answer())])));
        }
        // Asked "is X Y?" only: a list of what X can be needs no opposites.
        let Intent::IsProperty(x, y) = intent else { return None };
        let (other, stronger) = self.against(best, Kind::Opposite)?;
        Some(t.say(if stronger { "opposite_stronger" } else { "opposite_too" }, &[("x", x), ("y", y), ("z", &other.to)]))
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Conflict, Side};
    use super::*;

    fn fact(relation: Relation, to: &str, sources: u32) -> Fact {
        Fact { from: "zorb".into(), relation, to: to.into(), incoming: false, weight: 1.0, sources, credits: vec!["s".into()], text: None, matched: 1.0, sense: 0, ids: (0, 0) }
    }

    #[test]
    fn the_stronger_side_is_said_plainly_and_a_split_names_both() {
        let t = Templates::load(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/answer.lang")).unwrap();
        let (wet, dry, old) = (fact(Relation::HasProperty, "wet", 3), fact(Relation::HasProperty, "dry", 1), fact(Relation::HasProperty, "old", 1));
        let clash = |a: &Fact, b: &Fact| Conflicts::new(vec![Conflict::new(Kind::Opposite, Side::of(a), Side::of(b))]);
        let ask = |c: &Conflicts, f: &Fact| c.note(&t, &Intent::IsProperty("zorb".into(), f.to.clone()), std::slice::from_ref(f), "Yes.");
        let clear = clash(&dry, &wet);
        assert_eq!(ask(&clear, &wet), None);
        assert!(ask(&clear, &dry).unwrap().contains("more of what I've read says wet"));
        let split = clash(&dry, &old);
        assert!(ask(&split, &dry).unwrap().contains("dry") && ask(&split, &old).unwrap().contains("dry"));
        assert_eq!(split.note(&t, &Intent::WhatIs("zorb".into()), std::slice::from_ref(&dry), "Dry."), None);
        // A fact and its negative: the weaker is ruled out, a split is said to be one.
        let not = |sources| Side { relation: "NotHasProperty".into(), sources, ..Side::of(&dry) };
        let denied = |sources| Conflicts::new(vec![Conflict::new(Kind::Negative, Side::of(&dry), not(sources))]);
        assert_eq!(denied(4).beaten_by(&dry).unwrap().relation, "NotHasProperty");
        assert_eq!((denied(1).beaten_by(&dry), clear.beaten_by(&dry)), (None, None));
        assert!(ask(&denied(1), &dry).unwrap().starts_with("My sources disagree"));
    }
}
