//! Answering: recognises a small set of question types with rules, gathers facts from every
//! knowledge source (ConceptNet, Linked Open Data, the seed pack), ranks them by the question
//! type's relation priority, then agreeing sources, then weight, keeps only the dominant word
//! sense, and shows the best answer plus any others whose support is within a set ratio of it
//! (at most three). Below the confidence cut-off it says "I don't know". Credits each fact's
//! dataset. What the user asks it to remember is kept as records that can be listed, searched,
//! edited and deleted.
//!
//! The HDC memory has the final say: every fact in a reply is a stored edge or seed triple,
//! every credit comes from the source's metadata, and nothing goes beyond the templates.

mod again;
mod article;
mod asked;
mod asks;
pub mod capital;
mod chatty;
mod choice;
mod company;
mod credits;
pub mod conflict;
pub mod crisis;
mod define;
pub mod dev;
mod explain;
pub mod fact;
pub mod fair;
pub mod graph;
mod hedge;
mod lean;
mod leaning;
mod naming;
pub mod inherit;
pub mod intent;
pub mod knowledge;
pub mod lod;
pub mod names;
pub mod near;
mod only_name;
pub mod parse;
pub mod personal;
pub mod reason;
pub mod provenance;
mod guess;
pub mod alias;
mod own;
mod records;
mod records_say;
mod render;
mod retell;
mod abuse;
mod safe;
mod similar;
mod reply;
pub mod research;
pub mod roles;
mod what;
pub mod seed;
pub mod sense_pool;
pub mod senses;
pub mod templates;
mod told;
mod written;
mod turn;
mod whether;

use std::io;
use std::path::Path;

pub use credits::{Due, short};
pub use fact::Fact;
pub use graph::Graph;
pub use hedge::{STRONG, hedged, strong};
mod levels;
pub use levels::{Levels, May, WITHHELD};
pub use intent::{Intent, classify};
pub use knowledge::{Knowledge, Sources};
pub use personal::Personal;
pub use explain::Trace;
pub use reply::{Credit, Reply, Tier};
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
    /// A single-source HasProperty fact at or above this weight is said plainly, below it
    /// "can be" (`hedge`); two or more agreeing sources are always plain.
    pub strong: f32,
}

impl Default for Config {
    fn default() -> Self {
        Self { plain: 1.0, ratio: 0.7, seed_match: 0.5, recall: 0.5, strong: STRONG }
    }
}

/// The facts a reply shows: the best-ranked usable fact, then the next ones of the same kind
/// (relation and direction) within `ratio` of its support, at most [`MAX_FACTS`]. Other
/// relations never ride along ("dog can bark" is no answer to "what is a dog?").
pub fn select(ranked: &[Fact], cfg: &Config) -> (Vec<Fact>, Tier) {
    let mut usable = ranked.iter().filter(|f| f.matched >= cfg.seed_match && f.confidence() >= cfg.plain);
    let Some(best) = usable.next() else { return (Vec::new(), Tier::DontKnow) };
    let floor = cfg.ratio * best.support();
    let same_kind = |f: &&Fact| f.relation == best.relation && f.incoming == best.incoming;
    let mut shown = vec![best.clone()];
    shown.extend(usable.filter(same_kind).filter(|f| f.support() >= floor).take(MAX_FACTS - 1).cloned());
    (shown, Tier::Plain)
}

/// The facts a reply shows: "why" and "what if" take every candidate above the cut-off, up to
/// [`MAX_FACTS`] (for "what if", that many direct and indirect each); the rest use [`select`].
pub fn choose(intent: &Intent, ranked: &[Fact], cfg: &Config) -> (Vec<Fact>, Tier) {
    let usable = |f: &&Fact| f.matched >= cfg.seed_match && f.confidence() >= cfg.plain;
    let shown: Vec<Fact> = match intent {
        Intent::Why(_) => ranked.iter().filter(usable).take(MAX_FACTS).cloned().collect(),
        Intent::WhatIf(_) => {
            let direct = ranked.iter().filter(usable).filter(|f| f.text.is_none()).take(MAX_FACTS);
            direct.chain(ranked.iter().filter(usable).filter(|f| f.text.is_some()).take(MAX_FACTS)).cloned().collect()
        }
        Intent::WhatIs(_) => return reply::kind_first(ranked, cfg),
        _ => return select(ranked, cfg),
    };
    let tier = if shown.is_empty() { Tier::DontKnow } else { Tier::Plain };
    (shown, tier)
}

pub struct Answerer {
    pub knowledge: Knowledge,
    pub templates: Templates,
    pub personal: Personal,
    pub cfg: Config,
    last: Credit,
    /// Content words of the last few replies' facts: the recent topics that pick word senses.
    topics: std::collections::VecDeque<Vec<String>>,
    /// Whether the last reply was said with a doubt, or its sources disagree (see `credits`).
    doubt: Due,
    /// The facts the last reply stated (what `wrong` flags).
    last_facts: Vec<Fact>,
    /// Words no reply repeats (see `safe`). Always on.
    pub net: fairness::SafetyNet,
    pub levels: Levels,
    /// The last five questions, for "it", "what about X?" and "and where?".
    history: understand::History,
    /// The word last defined and the senses of it already said, for "what else does it mean?".
    defined: (String, Vec<String>),
    listed: Option<define::Listed>,
    /// The links about what was last asked with "What is …?".
    links: Vec<Fact>,
    /// What was asked of the last thing, for "what about X?", and what was before a question that
    /// was looked up (true) in between (see `again`).
    record: Option<again::Subject>,
    aside: Option<(again::Subject, bool)>,
    /// What the last questions were about, newest first, for "she", "its" and "and where?".
    said: std::collections::VecDeque<lean::Said>,
    /// The question of this turn in full, and what a record answered it for.
    read: Option<String>,
    told_for: Option<(Vec<String>, understand::records::Asked)>,
    /// How the last reply came about.
    trace: Option<Trace>,
    /// What the next message may answer (an offer, or "what do you mean by it?").
    pending: Option<turn::Pending>,
    /// How many replies to small talk this conversation has had, to vary them.
    chatted: usize,
    /// "By X I mean Y", as confirmed in earlier chats.
    pub aliases: alias::Aliases,
    /// Whose crisis line a crisis reply gives (see `crisis::here`).
    pub place: crisis::Place,
    /// The user's country, by code or name, for holidays.
    pub country: Option<String>,
    /// Set by a crisis message (only the line is given after it), and help shown for abuse.
    crisis: Option<understand::crisis::Who>,
    helped: Option<understand::abuse::Disclosure>,
    never: almanac::Never,
}

/// Replies whose topics still count as recent.
pub const RECENT_REPLIES: usize = 3;

impl Answerer {
    /// One ConceptNet image only (tests and simple use).
    pub fn open(image: &Path, templates: &Path, personal: &Path, cfg: Config) -> io::Result<Self> {
        Self::open_sources(&Sources { conceptnet: vec![image.to_path_buf()], ..Sources::default() }, templates, personal, cfg)
    }

    pub fn open_sources(sources: &Sources, templates: &Path, personal: &Path, cfg: Config) -> io::Result<Self> {
        Ok(Self { knowledge: Knowledge::open(sources)?, templates: Templates::load(templates)?, personal: Personal::open(personal)?, cfg, last: Credit::Nothing, doubt: Due::No, topics: Default::default(), last_facts: Vec::new(), net: fairness::SafetyNet::builtin(), levels: Default::default(), history: Default::default(), defined: Default::default(), listed: None, links: Vec::new(), record: None, aside: None, said: Default::default(), read: None, told_for: None, trace: None, pending: None, chatted: 0, aliases: alias::Aliases::open(personal)?, place: Default::default(), country: None, crisis: None, helped: None, never: almanac::Never::open(&records_say::never_path(personal))? })
    }

    /// Every candidate for a question, ranked (no cut-off yet).
    pub fn candidates(&self, intent: &Intent, line: &str) -> Vec<Fact> {
        let mut found = match intent {
            Intent::CommonGround(x, y) => reason::common_ground(&self.knowledge, x, y, line),
            Intent::WhatIf(x) => reason::what_if(&self.knowledge, x),
            Intent::Why(x) => reason::why(&self.knowledge, &self.templates, x, line),
            _ => self.knowledge.candidates(intent, line),
        };
        found.retain(|f| self.may_tell(&f.from, &format!("{} {}", f.to, f.text.as_deref().unwrap_or_default())));
        found
    }

    fn answer_from_facts(&mut self, line: &str, intent: Intent) -> Reply {
        self.knowledge.recent = self.topics.iter().flatten().cloned().collect();
        let ranked = self.candidates(&intent, line);
        let ranked = self.without_links(&intent, ranked);
        let (mut facts, mut tier) = choose(&intent, &ranked, &self.cfg);
        if let Some(clean) = self.knowledge.conflicts.undisputed(&ranked, &facts) {
            (facts, tier) = choose(&intent, &clean, &self.cfg);
        }
        if tier == Tier::Plain && matches!(intent, Intent::WhatIs(_)) && !facts.iter().any(reply::says_what) {
            return self.only_known(intent, facts);
        }
        let mut hedged = None;
        if tier == Tier::DontKnow
            && !matches!(intent, Intent::WhatIs(_))
            && self.knowledge.inherit
            && let Some(h) = inherit::inherit(&self.knowledge, &self.cfg, &intent, line)
            && h.facts.iter().all(|f| self.may_be_said(&intent, f))
        {
            hedged = Some(self.hedged_text(&intent, &h));
            facts = std::iter::once(h.parent).chain(h.facts).collect();
            tier = Tier::Inherited;
        }
        if tier == Tier::DontKnow {
            return self.stereotype_reply(&intent).or_else(|| self.contradicted_reply(&intent)).unwrap_or_else(|| self.dont_know(intent));
        }
        self.heard_of(&facts);
        self.last = Credit::Sources(render::credits(&facts));
        self.last_facts = facts.clone();
        let text = match hedged {
            Some(h) => render::with_online_credit(h, &facts),
            None => render::compose(&self.templates, &intent, &facts, crate::hedged(&facts, &self.cfg)),
        };
        self.doubt = if tier == Tier::Inherited || hedge::unsure(&intent, &facts, &self.cfg) { Due::Needed } else { Due::No };
        // Not to be rephrased, so that what the sources disagree on stays in.
        match self.knowledge.conflicts.note(&self.templates, &intent, &facts, &text) {
            Some((text, other)) => self.disagreed(&other, Reply { text, facts, intent: Intent::Worked, tier }),
            None => Reply { text, facts, intent, tier },
        }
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
                self.plain(if intent == Intent::Greeting { "greeting" } else { "frustration" }, &[], intent)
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
            Intent::Talk(_) | Intent::Told(_) | Intent::Unclear(_) | Intent::Declined | Intent::Cannot | Intent::Worked | Intent::Crisis => self.dont_know(intent),
            Intent::Credit => self.credit(intent),
            Intent::Sources => self.sources_asked(line),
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
