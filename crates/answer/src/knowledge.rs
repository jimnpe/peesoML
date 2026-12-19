//! Every knowledge source behind the answers: the ConceptNet image(s), the Linked Open Data
//! image(s) and the seed pack. Each question type has a relation priority; facts from all
//! sources are gathered, merged when they agree, and ranked by that priority, then by
//! agreeing sources, then by confidence.
//!
//! Word senses: where ConceptNet tags a concept's facts with WordNet senses (`cat` the animal,
//! `cat` the person), facts are counted per sense over all of the concept's edges, and only
//! the dominant sense's facts (and untagged ones) are used, unless the question names another
//! sense ("cat, the person").

use std::io;
use std::path::PathBuf;

use storage_mmap::Relation;

use crate::fact::{Fact, merge, rank};
use crate::graph::Graph;
use crate::intent::Intent;
use crate::lod::Lod;
use crate::seed::SeedPack;

/// Paths of the sources to open.
#[derive(Clone, Debug, Default)]
pub struct Sources {
    pub conceptnet: Vec<PathBuf>,
    pub lod: Vec<PathBuf>,
    pub seed: Option<PathBuf>,
}

pub struct Knowledge {
    pub graphs: Vec<Graph>,
    pub lods: Vec<Lod>,
    pub seed: Option<SeedPack>,
    /// Answer only from a concept's dominant (or named) WordNet sense (on by default).
    pub senses: bool,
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
fn phrase_forms(x: &str) -> Vec<String> {
    let mut v = vec![x.to_string()];
    for verb in [" is ", " are ", " was "] {
        if x.contains(verb) {
            v.push(x.replace(verb, " "));
        }
    }
    v
}

/// The sense to answer from: one the question names (its tag's last part, "person" for
/// `n/wn/person`), else the one with the most facts. `None` (use every fact) when the concept
/// has fewer than two tagged senses or the top two tie.
pub fn sense_choice(counts: &[u32; 64], names: &[String], line: &str) -> Option<usize> {
    let tagged: Vec<usize> = (0..64).filter(|&b| counts[b] > 0).collect();
    if tagged.len() < 2 {
        return None;
    }
    let words: Vec<String> = line.to_lowercase().split(|c: char| !c.is_alphanumeric()).map(str::to_string).collect();
    if let Some(&b) = tagged.iter().find(|&&b| names.get(b).and_then(|n| n.rsplit('/').next()).is_some_and(|last| words.iter().any(|w| w == last))) {
        return Some(b);
    }
    let mut by_count = tagged.clone();
    by_count.sort_by(|a, b| counts[*b].cmp(&counts[*a]).then(a.cmp(b)));
    (counts[by_count[0]] > counts[by_count[1]]).then_some(by_count[0])
}

impl Knowledge {
    pub fn open(s: &Sources) -> io::Result<Self> {
        Ok(Self {
            graphs: s.conceptnet.iter().map(|p| Graph::open(p)).collect::<io::Result<_>>()?,
            lods: s.lod.iter().map(|p| Lod::open(p)).collect::<io::Result<_>>()?,
            seed: s.seed.as_ref().map(|p| SeedPack::open(p)).transpose()?,
            senses: true,
        })
    }

    /// Facts about `x` for each (relation, direction) of `plan`, from every graph image.
    fn graph_facts(&self, x: &str, plan: &[(Relation, bool)], line: &str) -> Vec<Fact> {
        let out: Vec<Relation> = plan.iter().filter(|p| !p.1).map(|p| p.0).collect();
        let inc: Vec<Relation> = plan.iter().filter(|p| p.1).map(|p| p.0).collect();
        let mut facts = Vec::new();
        for g in &self.graphs {
            if let Some(id) = phrase_forms(x).iter().find_map(|p| g.resolve(p)) {
                let mut found = g.outgoing(id, &out);
                if !inc.is_empty() {
                    found.extend(g.incoming(id, &inc));
                }
                if self.senses && let Some(bit) = sense_choice(&g.sense_counts(id), g.sense_names(), line) {
                    found.retain(|f| f.sense == 0 || f.sense & (1 << bit) != 0);
                }
                facts.extend(found);
            }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_the_dominant_or_the_named_sense() {
        let names = vec!["n/wn/animal".to_string(), "n/wn/person".to_string()];
        let mut counts = [0u32; 64];
        (counts[0], counts[1]) = (5, 2);
        assert_eq!(sense_choice(&counts, &names, "what is a cat?"), Some(0));
        assert_eq!(sense_choice(&counts, &names, "what is a cat, the person?"), Some(1));
        counts[1] = 5;
        assert_eq!(sense_choice(&counts, &names, "what is a cat?"), None, "a tie keeps both");
        counts[1] = 0;
        assert_eq!(sense_choice(&counts, &names, "what is a cat?"), None, "one sense: nothing to choose");
    }
}
