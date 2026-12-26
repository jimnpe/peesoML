//! The fairness check in answering (see the `fairness` crate).
//!
//! - Every fact read from a graph, pack, LOD image or the seed pack passes `Knowledge::screen`:
//!   facts with a hiding usage label (slang, derogatory, slur, offensive, vulgar) and
//!   quarantined facts (group stereotypes, the user's flags, reviewed quarantines) are kept
//!   out and remembered in `withheld` for this question.
//! - So are facts that a fact with stronger evidence rules out (see `conflict`), also with the
//!   fairness check off. A reviewer can release them like any other.
//! - A question that asks for slang or informal meanings lets labelled facts through and says
//!   the label and its source.
//! - Asked directly about a quarantined stereotype ("is X Y?" with `X HasProperty Y` held back
//!   as one), it says it's a stereotype, not a fact, with the source.
//! - `wrong` flags the last answer's facts for this user (quarantined at once, listed for review).

use std::io;

use storage_mmap::Relation;

use crate::fact::Fact;
use crate::graph::Graph;
use crate::intent::Intent;
use crate::knowledge::Knowledge;
use crate::{Answerer, Credit, Reply, Tier, render, templates};

/// Relations a slang question looks through (what the sense is, then anything tied to it).
const SLANG: [(Relation, bool); 6] =
    [(Relation::IsA, false), (Relation::Synonym, false), (Relation::Synonym, true), (Relation::HasProperty, false), (Relation::RelatedTo, false), (Relation::RelatedTo, true)];

/// The fact was read from a dictionary (one sense of a word): ConceptNet's WordNet and
/// Wiktionary assertions.
pub fn from_dictionary(f: &Fact) -> bool {
    f.credits.iter().any(|c| c.contains("Wiktionary") || c.contains("WordNet"))
}

/// The fairness check's judgement of a fact.
pub fn assess(c: &fairness::Check, f: &Fact) -> fairness::Assessment {
    c.assess(&f.from, f.relation, &f.to, from_dictionary(f))
}

impl Knowledge {
    /// Drops facts the fairness check withholds (labelled ones pass when `labelled_ok`).
    pub fn screen(&self, facts: Vec<Fact>) -> Vec<Fact> {
        let labelled_ok = self.labelled_ok.get();
        facts
            .into_iter()
            .filter(|f| {
                let mut a = self.fairness.as_ref().map(|c| assess(c, f)).unwrap_or_default();
                if a.quarantine.is_none() && !a.released {
                    a.quarantine = self.conflicts.beaten_by(f).map(|by| fairness::Reason::Contradicted(format!("{} {} {}", by.from, by.relation, by.to)));
                }
                let keep = if labelled_ok { a.released || a.quarantine.is_none() } else { !a.hidden() };
                if !keep {
                    self.withheld.borrow_mut().push((f.clone(), a));
                }
                keep
            })
            .collect()
    }

    pub fn out(&self, g: &Graph, id: u64, rels: &[Relation]) -> Vec<Fact> {
        self.screen(g.outgoing(id, rels))
    }

    pub fn inc(&self, g: &Graph, id: u64, rels: &[Relation]) -> Vec<Fact> {
        self.screen(g.incoming(id, rels))
    }
}

fn credits_of(facts: &[&Fact]) -> String {
    let mut v: Vec<String> = Vec::new();
    for c in facts.iter().flat_map(|f| &f.credits) {
        if !v.contains(c) {
            v.push(c.clone());
        }
    }
    if v.is_empty() { "an unknown source".to_string() } else { templates::join(&v) }
}

impl Answerer {
    fn said(&mut self, name: &str, vars: &[(&str, &str)], intent: Intent, credit: Credit) -> Reply {
        self.last = credit;
        self.last_facts.clear();
        Reply { text: self.templates.say(name, vars), facts: Vec::new(), intent, tier: Tier::Plain }
    }

    /// "is X Y?" where `X HasProperty Y` (or another stereotype relation) was held back as a
    /// group stereotype: say so, with its source, instead of "I don't know".
    pub(crate) fn stereotype_reply(&mut self, intent: &Intent) -> Option<Reply> {
        let Intent::IsProperty(_, y) = intent else { return None };
        let withheld = self.knowledge.withheld.borrow().clone();
        let hits: Vec<&Fact> = withheld
            .iter()
            .filter(|(f, a)| matches!(a.quarantine, Some(fairness::Reason::Stereotype(_))) && f.to.eq_ignore_ascii_case(y))
            .map(|(f, _)| f)
            .collect();
        if hits.is_empty() {
            return None;
        }
        let sources = credits_of(&hits);
        let credit = Credit::Sources(hits.iter().flat_map(|f| f.credits.clone()).collect());
        let mut r = self.said("stereotype", &[("sources", &sources)], intent.clone(), credit);
        r.tier = Tier::Stereotype;
        Some(r)
    }

    /// "what does X mean in slang?", "is X offensive?": labelled facts about X, with the label
    /// and its source; else the label alone; else "I don't know of one".
    pub(crate) fn slang_reply(&mut self, x: &str, intent: Intent) -> Reply {
        let Some(check) = &self.knowledge.fairness else { return self.said("slang_none", &[("x", x)], intent, Credit::NoFacts) };
        let senses: Vec<fairness::usage::Sense> = check.usage.of(x).into_iter().cloned().collect();
        let (was_senses, was_ok) = (self.knowledge.senses, self.knowledge.labelled_ok.replace(true));
        // Every sense of the word, not only the dominant one: slang senses are rarely dominant.
        self.knowledge.senses = false;
        let found = crate::fact::rank(crate::fact::merge(self.knowledge.graph_facts(x, &SLANG, x)), &SLANG);
        (self.knowledge.senses, _) = (was_senses, self.knowledge.labelled_ok.replace(was_ok));
        let check = self.knowledge.fairness.as_ref().expect("checked above");
        let mut shown: Vec<(Fact, fairness::Assessment)> = Vec::new();
        for f in found.into_iter().filter(|f| f.confidence() >= self.cfg.plain) {
            let a = assess(check, &f);
            if !a.labels.is_empty() && shown.len() < crate::MAX_FACTS {
                shown.push((f, a));
            }
        }
        if shown.is_empty() {
            let Some(s) = senses.first() else { return self.said("slang_none", &[("x", x)], intent, Credit::NoFacts) };
            let usage = format!("{} ({}, {})", s.labels.names(), s.source, s.sense);
            return self.said("slang_label_only", &[("x", x), ("labels", &s.labels.names()), ("usage", &usage)], intent, Credit::Sources(vec![s.source.clone()]));
        }
        let mut labels = fairness::Labels::default();
        let mut usage: Vec<String> = Vec::new();
        for (_, a) in &shown {
            labels = labels.union(a.labels);
            if !usage.contains(&a.usage) {
                usage.push(a.usage.clone());
            }
        }
        let facts: Vec<Fact> = shown.into_iter().map(|(f, _)| f).collect();
        let sentence = render::reply(&self.templates, &Intent::WhatIs(x.to_string()), &facts, crate::hedged(&facts, &self.cfg));
        let sources = credits_of(&facts.iter().collect::<Vec<_>>());
        let text = self.templates.say("slang", &[("labels", &labels.names()), ("facts", &sentence), ("usage", &usage.join("; ")), ("sources", &sources)]);
        let mut credits: Vec<String> = facts.iter().flat_map(|f| f.credits.clone()).collect();
        credits.dedup();
        self.last = Credit::Sources(credits);
        self.last_facts = facts.clone();
        Reply { text, facts, intent, tier: Tier::Plain }
    }

    /// `wrong`: flag every fact of the last answer for this user, quarantined at once.
    pub(crate) fn flag_last(&mut self, reason: &str, intent: Intent) -> io::Result<Reply> {
        let facts = std::mem::take(&mut self.last_facts);
        let Some(check) = self.knowledge.fairness.as_mut() else { return Ok(self.said("flag_off", &[], intent, Credit::NoFacts)) };
        if facts.is_empty() {
            return Ok(self.said("flag_none", &[], intent, Credit::NoFacts));
        }
        let _leave = maintenance::writing()?;
        let (today, mut ids, mut what) = (crate::personal::today(), Vec::new(), Vec::new());
        for f in &facts {
            let id = check.flags.add(&today, &f.from, f.relation.name(), &f.to, &f.credits.join("; "), reason)?;
            fairness::review::audit(&check.audit, &today, "flag", &format!("flag {id}"))?;
            ids.push(id.to_string());
            what.push(format!("{} {} {}", f.from, f.relation.name(), f.to));
        }
        Ok(self.said("flagged", &[("facts", &templates::join(&what)), ("ids", &templates::join(&ids))], intent, Credit::NoFacts))
    }
}
