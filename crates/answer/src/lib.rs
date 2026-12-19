//! Answering: recognises a small set of question types with rules, gathers facts from every
//! knowledge source (ConceptNet, Linked Open Data, the seed pack), ranks them by the question
//! type's relation priority, then agreeing sources, then weight, and answers in confidence
//! tiers: strong facts plainly, middling ones hedged, weaker ones "I don't know". Credits the
//! dataset of every fact in the last answer and keeps what the user asks it to remember in
//! `personal.hdc`.
//!
//! The HDC memory has the final say: every fact in a reply is a stored edge or seed triple,
//! every credit comes from the source's own metadata, and nothing is generated beyond the
//! templates.

pub mod dev;
pub mod fact;
pub mod graph;
pub mod intent;
pub mod knowledge;
pub mod lod;
pub mod personal;
pub mod provenance;
mod render;
pub mod seed;
pub mod templates;

use std::io;
use std::path::Path;

pub use fact::Fact;
pub use graph::Graph;
pub use intent::{Intent, classify};
pub use knowledge::{Knowledge, Sources};
pub use personal::Personal;
pub use templates::Templates;

/// Most facts in one reply.
pub const MAX_FACTS: usize = 3;

/// The cut-offs (all chosen on `data/answer_dev.tsv`, never on EVAL_QUESTIONS.md).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Config {
    /// Facts at or above this confidence are stated plainly.
    pub plain: f32,
    /// Facts at or above this (and below `plain`) are hedged; below it, "I don't know".
    pub hedge: f32,
    /// Share of a seed triple's tokens the question must contain.
    pub seed_match: f32,
    /// A remembered sentence answers a question only above this key similarity.
    pub recall: f32,
}

impl Default for Config {
    fn default() -> Self {
        Self { plain: 1.0, hedge: 1.0, seed_match: 0.5, recall: 0.75 }
    }
}

/// How sure a reply is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tier {
    Plain,
    Hedged,
    DontKnow,
}

/// The facts a reply shows and how it says them.
pub fn select(ranked: &[Fact], cfg: &Config) -> (Vec<Fact>, Tier) {
    let usable = || ranked.iter().filter(|f| f.matched >= cfg.seed_match);
    let strong: Vec<Fact> = usable().filter(|f| f.confidence() >= cfg.plain).take(MAX_FACTS).cloned().collect();
    if !strong.is_empty() {
        return (strong, Tier::Plain);
    }
    let middling: Vec<Fact> = usable().filter(|f| f.confidence() >= cfg.hedge).take(MAX_FACTS).cloned().collect();
    if middling.is_empty() { (Vec::new(), Tier::DontKnow) } else { (middling, Tier::Hedged) }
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
    pub tier: Tier,
}

pub struct Answerer {
    pub knowledge: Knowledge,
    pub templates: Templates,
    pub personal: Personal,
    pub cfg: Config,
    last: Credit,
}

impl Answerer {
    /// One ConceptNet image only (tests and simple use).
    pub fn open(image: &Path, templates: &Path, personal: &Path, cfg: Config) -> io::Result<Self> {
        Self::open_sources(&Sources { conceptnet: vec![image.to_path_buf()], ..Sources::default() }, templates, personal, cfg)
    }

    pub fn open_sources(sources: &Sources, templates: &Path, personal: &Path, cfg: Config) -> io::Result<Self> {
        Ok(Self { knowledge: Knowledge::open(sources)?, templates: Templates::load(templates)?, personal: Personal::open(personal)?, cfg, last: Credit::Nothing })
    }

    fn plain(&self, name: &str, vars: &[(&str, &str)], intent: Intent) -> Reply {
        Reply { text: self.templates.say(name, vars), facts: Vec::new(), intent, tier: Tier::Plain }
    }

    fn dont_know(&mut self, intent: Intent) -> Reply {
        self.last = Credit::NoFacts;
        Reply { text: self.templates.say("unknown", &[]), facts: Vec::new(), intent, tier: Tier::DontKnow }
    }

    fn recall(&mut self, line: &str, intent: Intent) -> Option<Reply> {
        let (sentence, sim) = self.personal.best(line)?;
        if sim < self.cfg.recall {
            return None;
        }
        self.last = Credit::Personal;
        Some(self.plain("recall", &[("fact", &personal::second_person(&sentence))], intent))
    }

    fn answer_from_facts(&mut self, line: &str, intent: Intent) -> Reply {
        let ranked = self.knowledge.candidates(&intent, line);
        let (facts, tier) = select(&ranked, &self.cfg);
        if tier == Tier::DontKnow {
            return self.dont_know(intent);
        }
        let mut credits: Vec<String> = Vec::new();
        for c in facts.iter().flat_map(|f| &f.credits) {
            if !credits.contains(c) {
                credits.push(c.clone());
            }
        }
        self.last = Credit::Sources(credits);
        let text = render::reply(&self.templates, &intent, &facts, tier == Tier::Hedged);
        Reply { text, facts, intent, tier }
    }

    pub fn answer(&mut self, line: &str) -> io::Result<Reply> {
        let intent = classify(line);
        Ok(match intent {
            Intent::Greeting | Intent::Frustration => {
                self.last = Credit::NoFacts;
                let name = if intent == Intent::Greeting { "greeting" } else { "frustration" };
                self.plain(name, &[], intent)
            }
            Intent::Remember(ref s) => {
                let fact = self.personal.remember(s)?;
                self.last = Credit::Personal;
                self.plain("remembered", &[("fact", &fact)], intent.clone())
            }
            Intent::Credit => {
                let (name, sources) = match &self.last {
                    Credit::Sources(s) => ("credit", templates::join(s)),
                    Credit::Personal => ("credit_personal", String::new()),
                    Credit::NoFacts => ("credit_none", String::new()),
                    Credit::Nothing => ("credit_nothing", String::new()),
                };
                self.plain(name, &[("sources", &sources)], intent)
            }
            // Anything else: what the user told me first, then the seed pack.
            Intent::Unknown(_) => match self.recall(line, intent.clone()) {
                Some(r) => r,
                None => self.answer_from_facts(line, intent),
            },
            _ => {
                let reply = self.answer_from_facts(line, intent.clone());
                if reply.tier != Tier::DontKnow {
                    reply
                } else {
                    self.recall(line, intent.clone()).unwrap_or(reply)
                }
            }
        })
    }
}
