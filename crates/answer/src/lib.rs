//! Answering: recognises a small set of question types with rules, answers from the base
//! graph's typed relations (at most three facts, strongest edge weight first), says "I don't
//! know" when no fact passes the confidence threshold, credits the dataset of the last answer,
//! and keeps what the user asks it to remember in `personal.hdc`.
//!
//! The HDC memory has the final say: every fact in a reply is a stored edge, every credit is
//! the image's `.source` line, and nothing is generated beyond the templates.

pub mod dev;
pub mod graph;
pub mod intent;
pub mod personal;
pub mod templates;

use std::io;
use std::path::Path;

use storage_mmap::Relation;

pub use graph::{Fact, Graph};
pub use intent::{Intent, classify};
pub use personal::Personal;
pub use templates::Templates;

/// Facts below this edge weight are not shown (chosen on `data/answer_dev.tsv`).
pub const DEFAULT_FACT_THRESHOLD: f32 = 1.5;
/// A remembered sentence answers a question only above this key similarity (same dev file).
pub const DEFAULT_RECALL_THRESHOLD: f32 = 0.66;
/// Most facts in one reply.
pub const MAX_FACTS: usize = 3;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Config {
    pub fact_threshold: f32,
    pub recall_threshold: f32,
}

impl Default for Config {
    fn default() -> Self {
        Self { fact_threshold: DEFAULT_FACT_THRESHOLD, recall_threshold: DEFAULT_RECALL_THRESHOLD }
    }
}

/// Where the last answer came from, for "where did you learn that?".
#[derive(Clone, Debug, PartialEq)]
pub enum Credit {
    Nothing,
    Sources(Vec<String>),
    Personal,
    NoFacts,
}

#[derive(Clone, Debug)]
pub struct Reply {
    pub text: String,
    pub facts: Vec<Fact>,
    pub intent: Intent,
}

pub struct Answerer {
    pub graph: Graph,
    pub templates: Templates,
    pub personal: Personal,
    pub cfg: Config,
    last: Credit,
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

impl Answerer {
    pub fn open(image: &Path, templates: &Path, personal: &Path, cfg: Config) -> io::Result<Self> {
        Ok(Self { graph: Graph::open(image)?, templates: Templates::load(templates)?, personal: Personal::open(personal)?, cfg, last: Credit::Nothing })
    }

    fn concept(&self, x: &str) -> Option<u64> {
        phrase_forms(x).iter().find_map(|p| self.graph.resolve(p))
    }

    /// Every candidate fact for a graph question, ranked, before the threshold.
    pub fn candidate_facts(&self, intent: &Intent) -> Vec<Fact> {
        let out = |x: &str, r| self.concept(x).map_or_else(Vec::new, |id| self.graph.outgoing(id, r));
        match intent {
            Intent::WhatIs(x) => out(x, Relation::IsA),
            Intent::UsedFor(x) => out(x, Relation::UsedFor),
            Intent::Where(x) => out(x, Relation::AtLocation),
            Intent::Effects(x) => out(x, Relation::Causes),
            Intent::Opposite(x) => out(x, Relation::Antonym),
            Intent::CausesOf(x) => self.concept(x).map_or_else(Vec::new, |id| self.graph.incoming(id, Relation::Causes)),
            Intent::Why(x) => self.concept(x).map_or_else(Vec::new, |id| {
                let mut f = self.graph.incoming(id, Relation::Causes);
                f.extend(self.graph.outgoing(id, Relation::HasPrerequisite));
                f.sort_by(|a, b| b.weight.total_cmp(&a.weight));
                f
            }),
            Intent::IsProperty(x, y) => match (self.concept(x), self.graph.resolve(y)) {
                (Some(xi), Some(yi)) => [Relation::HasProperty, Relation::IsA, Relation::Antonym]
                    .into_iter()
                    .flat_map(|r| self.graph.outgoing(xi, r))
                    .filter(|f| f.to == yi)
                    .collect(),
                _ => Vec::new(),
            },
            _ => Vec::new(),
        }
    }

    fn render(&self, intent: &Intent, facts: &[Fact]) -> String {
        let names = |fs: &[&Fact], other: fn(&Fact) -> u64| -> Vec<String> { fs.iter().map(|f| self.graph.name(other(f))).collect() };
        let all: Vec<&Fact> = facts.iter().collect();
        let to = |f: &Fact| f.to;
        let from = |f: &Fact| f.from;
        match intent {
            Intent::WhatIs(x) => self.templates.facts("IsA", x, &names(&all, to)),
            Intent::UsedFor(x) => self.templates.facts("UsedFor", x, &names(&all, to)),
            Intent::Where(x) => self.templates.facts("AtLocation", x, &names(&all, to)),
            Intent::Effects(x) => self.templates.facts("Causes", x, &names(&all, to)),
            Intent::Opposite(x) => self.templates.facts("Antonym", x, &names(&all, to)),
            Intent::CausesOf(x) => self.templates.facts("CausedBy", x, &names(&all, from)),
            Intent::Why(x) => {
                let (causes, needs): (Vec<&Fact>, Vec<&Fact>) = all.iter().partition(|f| f.relation == Relation::Causes);
                let mut parts = Vec::new();
                if !causes.is_empty() {
                    parts.push(self.templates.facts("CausedBy", x, &names(&causes, from)));
                }
                if !needs.is_empty() {
                    parts.push(self.templates.facts("HasPrerequisite", x, &names(&needs, to)));
                }
                parts.join(" ")
            }
            Intent::IsProperty(x, y) => {
                let yes = facts.iter().any(|f| f.relation != Relation::Antonym);
                self.templates.yes_no(yes, x, y, &[])
            }
            _ => self.templates.say("unknown", &[]),
        }
    }

    fn recall(&mut self, line: &str, intent: Intent) -> Reply {
        if let Some((sentence, sim)) = self.personal.best(line)
            && sim >= self.cfg.recall_threshold
        {
            self.last = Credit::Personal;
            let text = self.templates.say("recall", &[("fact", &personal::second_person(&sentence))]);
            return Reply { text, facts: Vec::new(), intent };
        }
        self.last = Credit::NoFacts;
        Reply { text: self.templates.say("unknown", &[]), facts: Vec::new(), intent }
    }

    pub fn answer(&mut self, line: &str) -> io::Result<Reply> {
        let intent = classify(line);
        let say = |a: &Self, name: &str, vars: &[(&str, &str)], intent: Intent| Reply { text: a.templates.say(name, vars), facts: Vec::new(), intent };
        match intent {
            Intent::Greeting | Intent::Frustration => {
                self.last = Credit::NoFacts;
                let name = if intent == Intent::Greeting { "greeting" } else { "frustration" };
                Ok(say(self, name, &[], intent))
            }
            Intent::Remember(ref s) => {
                let fact = self.personal.remember(s)?;
                self.last = Credit::Personal;
                Ok(say(self, "remembered", &[("fact", &fact)], intent.clone()))
            }
            Intent::Credit => {
                let reply = match &self.last {
                    Credit::Sources(s) => say(self, "credit", &[("sources", &templates::join(s))], intent),
                    Credit::Personal => say(self, "credit_personal", &[], intent),
                    Credit::NoFacts => say(self, "credit_none", &[], intent),
                    Credit::Nothing => say(self, "credit_nothing", &[], intent),
                };
                Ok(reply)
            }
            Intent::Unknown(_) => Ok(self.recall(line, intent)),
            _ => {
                let mut facts = self.candidate_facts(&intent);
                facts.retain(|f| f.weight >= self.cfg.fact_threshold);
                facts.truncate(MAX_FACTS);
                if facts.is_empty() {
                    return Ok(self.recall(line, intent));
                }
                let mut sources: Vec<String> = Vec::new();
                for f in &facts {
                    if !sources.contains(&f.source) {
                        sources.push(f.source.clone());
                    }
                }
                self.last = Credit::Sources(sources);
                Ok(Reply { text: self.render(&intent, &facts), facts, intent })
            }
        }
    }
}
