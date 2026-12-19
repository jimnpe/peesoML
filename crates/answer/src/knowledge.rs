//! Every knowledge source behind the answers: the ConceptNet image(s), the Wikidata image(s),
//! the Linked Open Data image(s) and the seed pack. Each question type has a relation priority; facts from all
//! sources are gathered, merged when they agree, and ranked by that priority, then by
//! agreeing sources, then by confidence.
//!
//! Word senses: every source's concept for a word is its own sense (ConceptNet's WordNet
//! senses, each Wikidata item of that name); they compete by name, context, case and
//! dominance, and only the winner's facts are used (see `sense_pool`).

use std::collections::HashSet;
use std::io;
use std::path::PathBuf;

use storage_mmap::Relation;

use crate::fact::{Fact, merge, rank};
use crate::graph::Graph;
use crate::intent::Intent;
use crate::lod::Lod;
use crate::seed::SeedPack;
use crate::sense_pool::{self, content_words};

/// Paths of the sources to open.
#[derive(Clone, Debug, Default)]
pub struct Sources {
    pub conceptnet: Vec<PathBuf>,
    pub lod: Vec<PathBuf>,
    /// Wikidata images (`peeso-cli compile-wikidata`), searched like ConceptNet images.
    pub wikidata: Vec<PathBuf>,
    pub seed: Option<PathBuf>,
}

pub struct Knowledge {
    pub graphs: Vec<Graph>,
    pub lods: Vec<Lod>,
    pub seed: Option<SeedPack>,
    /// Answer only from the winning sense of a word across sources (on by default).
    pub senses: bool,
    /// Content words of recent topics (set by the answerer after each reply; empty for the dev
    /// list, where every question stands alone).
    pub recent: Vec<String>,
}

const OUT: bool = false;
const IN: bool = true;

/// The relation priority (relation, followed backwards?) for a question type. "what is":
/// IsA, then HasProperty, then UsedFor, then the rest.
pub fn priority(intent: &Intent) -> Vec<(Relation, bool)> {
    use Relation::*;
    match intent {
        Intent::WhatIs(_) => vec![(IsA, OUT), (HasProperty, OUT), (UsedFor, OUT), (CapableOf, OUT), (PartOf, OUT), (AtLocation, OUT), (Synonym, OUT), (RelatedTo, OUT)],
        Intent::UsedFor(_) => vec![(UsedFor, OUT), (CapableOf, OUT)],
        Intent::Where(_) => vec![(AtLocation, OUT), (PartOf, OUT)],
        Intent::Effects(_) => vec![(Causes, OUT)],
        Intent::CausesOf(_) => vec![(Causes, IN), (HasPrerequisite, OUT)],
        Intent::Why(_) => vec![(Causes, IN), (HasPrerequisite, OUT), (MotivatedByGoal, OUT)],
        Intent::Opposite(_) => vec![(Antonym, OUT), (DistinctFrom, OUT)],
        Intent::IsProperty(..) => vec![(HasProperty, OUT), (IsA, OUT), (Antonym, OUT)],
        Intent::Unknown(_) => vec![(Causes, IN)],
        _ => Vec::new(),
    }
}

/// The phrase, and the phrase without "is"/"are" ("computer is slow" → "computer slow").
pub fn phrase_forms(x: &str) -> Vec<String> {
    let mut v = vec![x.to_string()];
    for verb in [" is ", " are ", " was "] {
        if x.contains(verb) {
            v.push(x.replace(verb, " "));
        }
    }
    v
}

impl Knowledge {
    pub fn open(s: &Sources) -> io::Result<Self> {
        Ok(Self {
            graphs: s.conceptnet.iter().chain(&s.wikidata).map(|p| Graph::open(p)).collect::<io::Result<_>>()?,
            lods: s.lod.iter().map(|p| Lod::open(p)).collect::<io::Result<_>>()?,
            seed: s.seed.as_ref().map(|p| SeedPack::open(p)).transpose()?,
            senses: true,
            recent: Vec::new(),
        })
    }

    /// Facts about `x` for each (relation, direction) of `plan`, from every graph image, from
    /// the winning sense(s) only (see `sense_pool`).
    pub(crate) fn graph_facts(&self, x: &str, plan: &[(Relation, bool)], line: &str) -> Vec<Fact> {
        let out: Vec<Relation> = plan.iter().filter(|p| !p.1).map(|p| p.0).collect();
        let inc: Vec<Relation> = plan.iter().filter(|p| p.1).map(|p| p.0).collect();
        let mut ids: Vec<(usize, u64)> = Vec::new();
        for (gi, g) in self.graphs.iter().enumerate() {
            if let Some(found) = phrase_forms(x).iter().map(|p| g.resolve_all(p)).find(|v| !v.is_empty()) {
                ids.extend(found.into_iter().map(|id| (gi, id)));
            }
        }
        let chosen = if self.senses {
            let own: HashSet<String> = content_words(x).into_iter().collect();
            let context: HashSet<String> = content_words(line).into_iter().chain(self.recent.iter().cloned()).filter(|w| !own.contains(w)).collect();
            sense_pool::choose(&sense_pool::senses(&self.graphs, &ids, line, &context))
        } else {
            Vec::new()
        };
        let mut facts = Vec::new();
        for &(gi, id) in &ids {
            let g = &self.graphs[gi];
            let mut found = g.outgoing(id, &out);
            if !inc.is_empty() {
                found.extend(g.incoming(id, &inc));
            }
            if self.senses {
                found.retain(|f| sense_pool::keeps(&chosen, gi, id, f.sense));
            }
            facts.extend(found);
        }
        for l in &self.lods {
            facts.extend(l.facts(x, &out, false));
            if !inc.is_empty() {
                facts.extend(l.facts(x, &inc, true));
            }
        }
        facts
    }

    /// Every candidate fact for a question, merged and ranked (no confidence cut yet).
    /// `line` is the whole question, for seed-pack token matching.
    pub fn candidates(&self, intent: &Intent, line: &str) -> Vec<Fact> {
        let plan = priority(intent);
        let mut facts = match intent {
            Intent::WhatIs(x) | Intent::UsedFor(x) | Intent::Where(x) | Intent::Effects(x) | Intent::CausesOf(x) | Intent::Why(x) | Intent::Opposite(x) => self.graph_facts(x, &plan, line),
            Intent::IsProperty(x, y) => {
                let y = y.to_lowercase();
                let mut f = self.graph_facts(x, &plan, line);
                f.retain(|f| f.to.to_lowercase() == y);
                f
            }
            _ => Vec::new(),
        };
        if let Some(seed) = &self.seed {
            match intent {
                Intent::Effects(x) => {
                    facts.extend(seed.named(x, false));
                    facts.extend(seed.matches(line, false));
                }
                Intent::CausesOf(x) => {
                    facts.extend(seed.named(x, true));
                    facts.extend(seed.matches(line, true));
                }
                Intent::Why(_) | Intent::Unknown(_) => facts.extend(seed.matches(line, true)),
                _ => {}
            }
        }
        rank(merge(facts), &plan)
    }
}
