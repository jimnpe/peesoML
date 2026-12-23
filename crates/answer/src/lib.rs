//! Answering: recognises a small set of question types with rules, gathers facts from every
//! knowledge source (ConceptNet, Linked Open Data, the seed pack), ranks them by the question
//! type's relation priority, then agreeing sources, then weight, keeps only the dominant word
//! sense, and shows the best answer plus any others whose support is within a set ratio of it
//! (at most three). Below the confidence cut-off it says "I don't know". Credits the dataset of
//! every fact in the last answer. What the user asks it to remember is kept as structured
//! records (subject, relation, slot, value, sentence, date, source) that can be listed,
//! searched, edited and deleted.
//!
//! The HDC memory has the final say: every fact in a reply is a stored edge or seed triple,
//! every credit comes from the source's own metadata, and nothing is generated beyond the
//! templates.

pub mod dev;
pub mod fact;
pub mod fair;
pub mod graph;
pub mod inherit;
pub mod intent;
pub mod knowledge;
pub mod lod;
pub mod names;
pub mod parse;
pub mod personal;
pub mod reason;
pub mod provenance;
mod render;
mod safe;
pub mod seed;
pub mod sense_pool;
pub mod senses;
pub mod templates;
mod turn;

use std::io;
use std::path::Path;

pub use fact::Fact;
pub use graph::Graph;
pub use intent::{Intent, classify};
pub use knowledge::{Knowledge, Sources};
pub use personal::Personal;
pub use templates::Templates;
pub use turn::question_of;

/// How credits of facts read online begin (the `online.hdc` image's dataset name).
pub const ONLINE_CREDIT: &str = "read online";

/// Most facts in one reply.
pub const MAX_FACTS: usize = 3;

/// The cut-offs (all chosen on `data/answer_dev.tsv`, never on EVAL_QUESTIONS.md).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Config {
    /// Facts below this confidence are never shown ("I don't know" when none is left).
    pub plain: f32,
    /// Other answers are shown only when their support is at least this share of the best's.
    pub ratio: f32,
    /// Share of a seed triple's tokens the question must contain.
    pub seed_match: f32,
    /// Share of a remembered record's subject words the question must name.
    pub recall: f32,
    /// A single-source HasProperty fact at or above this weight is said plainly ("is");
    /// below it, "can be". Facts with two or more agreeing sources are always plain.
    /// Chosen on the dev list (`answer-dev`).
    pub strong: f32,
}

impl Default for Config {
    fn default() -> Self {
        Self { plain: 1.0, ratio: 0.7, seed_match: 0.5, recall: 0.5, strong: STRONG }
    }
}

/// The dev-chosen strong-fact weight (see [`Config::strong`]).
pub const STRONG: f32 = f32::INFINITY;

/// Whether a fact is strong enough to be said without "can be".
pub fn strong(f: &Fact, cfg: &Config) -> bool {
    f.sources >= 2 || f.weight >= cfg.strong
}

/// Whether a HasProperty answer hedges: some fact of that relation is not strong.
pub fn hedged(facts: &[Fact], cfg: &Config) -> bool {
    facts.iter().any(|f| f.relation == storage_mmap::Relation::HasProperty && !strong(f, cfg))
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
    /// Asked about a group stereotype the fairness check holds back: "that's a stereotype, not a fact".
    Stereotype,
}

/// The facts a reply shows: the best-ranked usable fact, then the next ones of the same kind
/// (relation and direction) whose support is within `ratio` of it, at most [`MAX_FACTS`].
/// Other relations are not alternative answers to the same question ("dog is an animal" vs
/// "dog can bark"), so they never ride along; comparing across them lost on the dev list.
pub fn select(ranked: &[Fact], cfg: &Config) -> (Vec<Fact>, Tier) {
    let mut usable = ranked.iter().filter(|f| f.matched >= cfg.seed_match && f.confidence() >= cfg.plain);
    let Some(best) = usable.next() else { return (Vec::new(), Tier::DontKnow) };
    let floor = cfg.ratio * best.support();
    let same_kind = |f: &&Fact| f.relation == best.relation && f.incoming == best.incoming;
    let mut shown = vec![best.clone()];
    shown.extend(usable.filter(same_kind).filter(|f| f.support() >= floor).take(MAX_FACTS - 1).cloned());
    (shown, Tier::Plain)
}

/// The facts a reply shows for any question type: causes ("why") and dependents ("what if")
/// take every candidate above the confidence cut-off, up to [`MAX_FACTS`] (for "what if", up to
/// that many direct and that many indirect ones); the rest use [`select`].
pub fn choose(intent: &Intent, ranked: &[Fact], cfg: &Config) -> (Vec<Fact>, Tier) {
    let usable = |f: &&Fact| f.matched >= cfg.seed_match && f.confidence() >= cfg.plain;
    let shown: Vec<Fact> = match intent {
        Intent::Why(_) => ranked.iter().filter(usable).take(MAX_FACTS).cloned().collect(),
        Intent::WhatIf(_) => {
            let direct = ranked.iter().filter(usable).filter(|f| f.text.is_none()).take(MAX_FACTS);
            direct.chain(ranked.iter().filter(usable).filter(|f| f.text.is_some()).take(MAX_FACTS)).cloned().collect()
        }
        _ => return select(ranked, cfg),
    };
    let tier = if shown.is_empty() { Tier::DontKnow } else { Tier::Plain };
    (shown, tier)
}

/// Where the last answer came from, for "where did you learn that?".
#[derive(Clone, Debug, PartialEq)]
pub enum Credit {
    Nothing,
    Sources(Vec<String>),
    /// Where the remembered record came from ("told by user on 2026-12-19 (record 3)").
    Personal(String),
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
    /// Content words of the last few replies' facts: the recent topics that pick word senses.
    topics: std::collections::VecDeque<Vec<String>>,
    /// The facts the last reply stated (what `wrong` flags).
    last_facts: Vec<Fact>,
    /// Words no reply repeats (see `safe`). Always on.
    pub net: fairness::SafetyNet,
    /// The last five questions, for "it", "what about X?" and "and where?".
    history: understand::History,
    /// What the next message may answer (an offer, or "what do you mean by it?").
    pending: Option<turn::Pending>,
}

/// Replies whose topics still count as recent.
pub const RECENT_REPLIES: usize = 3;

impl Answerer {
    /// One ConceptNet image only (tests and simple use).
    pub fn open(image: &Path, templates: &Path, personal: &Path, cfg: Config) -> io::Result<Self> {
        Self::open_sources(&Sources { conceptnet: vec![image.to_path_buf()], ..Sources::default() }, templates, personal, cfg)
    }

    pub fn open_sources(sources: &Sources, templates: &Path, personal: &Path, cfg: Config) -> io::Result<Self> {
        Ok(Self { knowledge: Knowledge::open(sources)?, templates: Templates::load(templates)?, personal: Personal::open(personal)?, cfg, last: Credit::Nothing, topics: Default::default(), last_facts: Vec::new(), net: fairness::SafetyNet::builtin(), history: Default::default(), pending: None })
    }

    fn plain(&self, name: &str, vars: &[(&str, &str)], intent: Intent) -> Reply {
        Reply { text: self.templates.say(name, vars), facts: Vec::new(), intent, tier: Tier::Plain }
    }

    fn dont_know(&mut self, intent: Intent) -> Reply {
        self.last = Credit::NoFacts;
        // "is X Y?" with no fact linking them: not knowing of one is not a no (DECISIONS 2026-12-21).
        let text = match &intent {
            Intent::IsProperty(x, y) => self.templates.say("none_known", &[("x", x), ("y", y)]),
            _ => self.templates.say("unknown", &[]),
        };
        self.last_facts.clear();
        Reply { text, facts: Vec::new(), intent, tier: Tier::DontKnow }
    }

    fn forget(&mut self, what: &str, intent: Intent) -> io::Result<Reply> {
        let hit = self.personal.best(what).filter(|h| h.1 >= self.cfg.recall).map(|h| h.0.id);
        self.last = Credit::NoFacts;
        let Some(id) = hit else { return Ok(self.plain("forget_none", &[], intent)) };
        let r = self.personal.delete(id, "forget")?;
        Ok(self.plain("forgotten", &[("fact", &personal::second_person(&r.sentence))], intent))
    }

    /// Every candidate for a question, ranked (no cut-off yet).
    pub fn candidates(&self, intent: &Intent, line: &str) -> Vec<Fact> {
        match intent {
            Intent::CommonGround(x, y) => reason::common_ground(&self.knowledge, x, y, line),
            Intent::WhatIf(x) => reason::what_if(&self.knowledge, x),
            Intent::Why(x) => reason::why(&self.knowledge, &self.templates, x, line),
            _ => self.knowledge.candidates(intent, line),
        }
    }

    fn answer_from_facts(&mut self, line: &str, intent: Intent) -> Reply {
        self.knowledge.recent = self.topics.iter().flatten().cloned().collect();
        let ranked = self.candidates(&intent, line);
        let (mut facts, mut tier) = choose(&intent, &ranked, &self.cfg);
        let mut hedged = None;
        if tier == Tier::DontKnow
            && self.knowledge.inherit
            && let Some(h) = inherit::inherit(&self.knowledge, &self.cfg, &intent, line)
        {
            hedged = Some(self.hedged_text(&intent, &h));
            facts = std::iter::once(h.parent).chain(h.facts).collect();
            tier = Tier::Inherited;
        }
        if tier == Tier::DontKnow {
            return self.stereotype_reply(&intent).unwrap_or_else(|| self.dont_know(intent));
        }
        let words = facts.iter().flat_map(|f| sense_pool::content_words(&format!("{} {}", f.from, f.to))).collect();
        self.topics.push_back(words);
        if self.topics.len() > RECENT_REPLIES {
            self.topics.pop_front();
        }
        self.last = Credit::Sources(render::credits(&facts));
        self.last_facts = facts.clone();
        let text = match hedged {
            Some(h) => render::with_online_credit(h, &facts),
            None => render::compose(&self.templates, &intent, &facts, crate::hedged(&facts, &self.cfg)),
        };
        Reply { text, facts, intent, tier }
    }

    /// "As a Y, X is probably used for Z." (template `inherit_<Relation>` of the parent's facts).
    fn hedged_text(&self, intent: &Intent, h: &inherit::Inherited) -> String {
        let x = render::subject(intent);
        let y = h.parent.answer();
        let list: Vec<String> = h.facts.iter().map(|f| f.answer().to_string()).collect();
        let name = format!("inherit_{}", h.facts[0].relation.name());
        self.templates.say(&name, &[("a", inherit::article(y)), ("y", y), ("x", x), ("list", &templates::join(&list))])
    }

    /// Forgets the recent topics (each paired-test question stands alone).
    pub fn reset_topics(&mut self) {
        self.topics.clear();
        self.history.clear();
        self.pending = None;
        self.last_facts.clear();
    }

    fn answer_unchecked(&mut self, line: &str) -> io::Result<Reply> {
        let intent = classify(line);
        self.knowledge.withheld.borrow_mut().clear();
        Ok(match intent {
            Intent::Wrong(ref r) => {
                let r = r.clone();
                self.flag_last(&r, intent)?
            }
            Intent::Slang(ref x) => {
                let x = x.clone();
                self.slang_reply(&x, intent)
            }
            Intent::Greeting | Intent::Frustration => {
                self.last = Credit::NoFacts;
                let name = if intent == Intent::Greeting { "greeting" } else { "frustration" };
                self.plain(name, &[], intent)
            }
            Intent::Remember(ref s) => {
                let fact = self.personal.remember(s)?;
                let origin = self.personal.records.last().map(Personal::origin).unwrap_or_default();
                self.last = Credit::Personal(origin);
                self.plain("remembered", &[("fact", &fact)], intent.clone())
            }
            Intent::Forget(ref s) => {
                let s = s.clone();
                self.forget(&s, intent)?
            }
            Intent::Talk(_) | Intent::Told(_) | Intent::Unclear(_) | Intent::Declined => self.dont_know(intent),
            Intent::Credit => {
                let (name, sources) = match &self.last {
                    Credit::Sources(s) => ("credit", templates::join(s)),
                    Credit::Personal(o) => ("credit_personal", o.clone()),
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
