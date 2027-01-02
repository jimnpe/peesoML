//! Every knowledge source behind the answers: the ConceptNet image(s), the Wikidata image(s),
//! the Linked Open Data image(s) and the seed pack. Each question type has a relation priority; facts from all
//! sources are gathered, merged when they agree, and ranked by that priority, then by
//! agreeing sources, then by confidence.
//!
//! Word senses: every source's concept for a word is its own sense (ConceptNet's WordNet
//! senses, each Wikidata item of that name); they compete by name, context, case and
//! dominance, and only the winner's facts are used (see `sense_pool`).

use crate::roles::{Role, declared};
use std::collections::HashSet;
use std::io;
use std::path::{Path, PathBuf};

use storage_mmap::Relation;

use crate::conflict::{self, Conflicts};
use crate::near::Near;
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
    /// The quarantine of facts read online (`online.hdc`): searched for every word, outside
    /// the sense competition, and always shown with their credit.
    pub online: Vec<PathBuf>,
    /// Hand-written fact packs (`peeso-cli compile-pack`, e.g. the IT pack): curated, so
    /// searched for every word outside the sense competition, each fact credited to its line.
    pub packs: Vec<PathBuf>,
    pub seed: Option<PathBuf>,
    /// Dictionaries (`peeso-cli compile-dictionary`), the first with the word is used.
    pub dictionaries: Vec<PathBuf>,
    /// Almanacs (`peeso-cli compile-wikidata --wide`): dates, places, counts and makers.
    pub almanacs: Vec<PathBuf>,
}

pub struct Knowledge {
    pub graphs: Vec<Graph>,
    pub online: Vec<Graph>,
    pub packs: Vec<Graph>,
    pub lods: Vec<Lod>,
    pub seed: Option<SeedPack>,
    /// Answer only from the winning sense of a word across sources (on by default).
    pub senses: bool,
    /// One-hop inheritance through IsA parents when nothing answers directly (off by default since 2026-12-19: 2 right, 4 wrong on the probe).
    pub inherit: bool,
    /// Content words of recent topics (set by the answerer after each reply; empty for the dev
    /// list, where every question stands alone).
    pub recent: Vec<String>,
    /// Shared facts that align two senses of different sources (set on the dev list).
    pub min_shared: usize,
    /// Sense merges seen since the last `take_merges`, for the audit log ("word<TAB>a = b (why)").
    pub merges: std::cell::RefCell<Vec<String>>,
    /// The fairness check (usage labels, group stereotypes, flags); `None` turns it off.
    pub fairness: Option<fairness::Check>,
    /// Facts the fairness check kept out of the current question, with why (see `fair`).
    pub withheld: std::cell::RefCell<Vec<(Fact, fairness::Assessment)>>,
    /// The question asks for slang or informal meanings: labelled facts are let through.
    pub labelled_ok: std::cell::Cell<bool>,
    /// Facts that contradict each other, from `<first image>.conflicts`.
    pub conflicts: Conflicts,
    /// Words close in meaning, when `<first image>.near` is there.
    pub near: Option<Near>,
    /// What words mean (see `define`).
    pub dictionaries: Vec<dictionary::Dictionary>,
    /// Who, when, where and how many, for things with a name (see `records`).
    pub almanacs: Vec<almanac::Almanac>,
    /// Parts outside this crate that are on and use data of their own ("online", "converse").
    pub also: Vec<&'static str>,
    /// How many of them are built in; the rest were read online (`<overlay>.almanac`).
    built_in: usize,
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

/// The almanacs of what was read online, beside the overlays that have one.
fn online_notes(overlays: &[PathBuf]) -> Vec<PathBuf> {
    overlays.iter().map(|p| PathBuf::from(format!("{}.almanac", p.display()))).filter(|p| p.exists()).collect()
}

impl Knowledge {
    pub fn open(s: &Sources) -> io::Result<Self> {
        Ok(Self {
            graphs: declared(s.conceptnet.iter().chain(&s.wikidata), None)?,
            online: declared(s.online.iter().filter(|p| p.exists()), Some(Role::Description))?,
            // A pack's facts are definitions unless it says otherwise.
            packs: declared(s.packs.iter(), Some(Role::Definition))?,
            lods: s.lod.iter().map(|p| Lod::open(p)).collect::<io::Result<_>>()?,
            seed: s.seed.as_ref().map(|p| SeedPack::open(p)).transpose()?,
            senses: true,
            inherit: false,
            recent: Vec::new(),
            min_shared: sense_pool::MIN_SHARED,
            merges: Default::default(),
            fairness: None,
            withheld: Default::default(),
            labelled_ok: Default::default(),
            conflicts: s.conceptnet.first().map(|p| Conflicts::open(&conflict::path_of(p))).transpose()?.unwrap_or_default(),
            dictionaries: crate::define::open(&s.dictionaries)?,
            almanacs: s.almanacs.iter().chain(&online_notes(&s.online)).map(|p| almanac::Almanac::open(p)).collect::<io::Result<_>>()?,
            built_in: s.almanacs.len(),
            also: Vec::new(),
            near: s.conceptnet.first().map(|p| Near::beside(p)),
        })
    }

    /// The overlay and the almanac of what was read online beside it, opened again after a
    /// search wrote to them.
    pub fn reopen_online(&mut self, overlay: &Path) -> io::Result<()> {
        self.online = declared(Some(overlay).filter(|p| p.exists()).into_iter(), Some(Role::Description))?;
        self.almanacs.truncate(self.built_in);
        for p in online_notes(&[overlay.to_path_buf()]) {
            self.almanacs.push(almanac::Almanac::open(&p)?);
        }
        Ok(())
    }

    /// Whether a source has a concept of this name (`exact`: no dictionary forms).
    pub(crate) fn names(&self, x: &str, exact: bool) -> bool {
        self.graphs.iter().chain(&self.packs).chain(&self.online).any(|g| if exact { g.resolve_exact(x) } else { g.resolve(x) }.is_some())
    }

    /// Whether the fairness lists have `x`, or its singular, as a group of people.
    pub(crate) fn group(&self, x: &str) -> bool {
        self.fairness.as_ref().is_some_and(|f| [x, x.strip_suffix('s').unwrap_or(x)].iter().any(|w| !f.groups.categories_of(w).is_empty()))
    }

    /// Every graph id named `x`, and the winning sense(s) among them (empty with senses off).
    fn senses_of(&self, x: &str, line: &str) -> (Vec<(usize, u64)>, Vec<sense_pool::Sense>) {
        let mut ids: Vec<(usize, u64)> = Vec::new();
        for (gi, g) in self.graphs.iter().enumerate() {
            if let Some(found) = phrase_forms(x).iter().map(|p| g.resolve_all(p)).find(|v| !v.is_empty()) {
                ids.extend(found.into_iter().map(|id| (gi, id)));
            }
        }
        if !self.senses {
            return (ids, Vec::new());
        }
        let own: HashSet<String> = content_words(x).into_iter().collect();
        let context: HashSet<String> = content_words(line).into_iter().chain(self.recent.iter().cloned()).filter(|w| !own.contains(w)).collect();
        let in_wordnet = ids.iter().any(|&(gi, id)| self.graphs[gi].in_wordnet(id));
        let (chosen, log) = sense_pool::choose(&sense_pool::senses(&self.graphs, &ids, line), &context, in_wordnet, self.min_shared);
        self.merges.borrow_mut().extend(log.into_iter().map(|l| format!("{x}\t{l}")));
        (ids, chosen)
    }

    /// The English Wikipedia title of `x`'s dominant sense, when that sense is (or is merged
    /// with) a Wikidata item with a sitelink; `None` otherwise (search then looks `x` up by
    /// its own name).
    pub fn wikipedia_title(&self, x: &str, line: &str) -> Option<String> {
        let (ids, chosen) = self.senses_of(x, line);
        let winners: Vec<(usize, u64)> = if self.senses { chosen.iter().map(|s| (s.graph, s.id)).collect() } else { ids };
        winners.iter().find_map(|&(gi, id)| self.graphs[gi].sitelink(id).map(str::to_string))
    }

    /// Words that describe `x`'s dominant sense (its facts' targets and WordNet tag) and the
    /// question's other content words: context for choosing among a disambiguation page's links.
    pub fn sense_words(&self, x: &str, line: &str) -> HashSet<String> {
        let (ids, chosen) = self.senses_of(x, line);
        let pool = if chosen.is_empty() { sense_pool::senses(&self.graphs, &ids, line) } else { chosen };
        let own: HashSet<String> = content_words(x).into_iter().collect();
        pool.into_iter().flat_map(|s| s.words).chain(content_words(line)).filter(|w| !own.contains(w)).collect()
    }

    /// What the images say about `x` in any sense, to tell which of a dictionary's senses
    /// people mean.
    pub(crate) fn around(&self, x: &str) -> crate::define::Around {
        let own: HashSet<String> = content_words(x).into_iter().collect();
        let mut out = crate::define::Around::default();
        for (g, id) in self.graphs.iter().chain(&self.packs).flat_map(|g| g.resolve_all(x).into_iter().map(move |id| (g, id))) {
            let (to, from) = (g.outgoing(id, &Relation::ALL), g.incoming(id, &Relation::ALL));
            for (f, other) in to.iter().map(|f| (f, &f.to)).chain(from.iter().map(|f| (f, &f.from))) {
                let words = content_words(other);
                if !f.incoming && matches!(f.relation, Relation::IsA | Relation::Synonym)
                    && let Some(kind) = words.last()
                {
                    let support = out.kinds.entry(kind.clone()).or_default();
                    *support = support.max(f.support());
                }
                let share = match f.relation {
                    Relation::IsA => 8.0,
                    Relation::Synonym => 4.0,
                    Relation::RelatedTo => 0.5,
                    _ => 1.0,
                };
                words.into_iter().filter(|w| !own.contains(w)).for_each(|w| *out.words.entry(w).or_default() += share);
            }
        }
        out
    }

    /// Facts about `x` for each (relation, direction) of `plan`, from every graph image, from
    /// the winning sense(s) only (see `sense_pool`).
    pub(crate) fn graph_facts(&self, x: &str, plan: &[(Relation, bool)], line: &str) -> Vec<Fact> {
        let out: Vec<Relation> = plan.iter().filter(|p| !p.1).map(|p| p.0).collect();
        let inc: Vec<Relation> = plan.iter().filter(|p| p.1).map(|p| p.0).collect();
        let (ids, chosen) = self.senses_of(x, line);
        let mut facts = Vec::new();
        for &(gi, id) in &ids {
            let g = &self.graphs[gi];
            let mut found = self.out(g, id, &out);
            if !inc.is_empty() {
                found.extend(self.inc(g, id, &inc));
            }
            if self.senses {
                found.retain(|f| sense_pool::keeps(&chosen, gi, id, f.sense));
            }
            facts.extend(found);
        }
        for g in self.packs.iter().chain(&self.online) {
            for id in phrase_forms(x).iter().map(|p| g.resolve_all(p)).find(|v| !v.is_empty()).unwrap_or_default() {
                facts.extend(self.out(g, id, &out));
                if !inc.is_empty() {
                    facts.extend(self.inc(g, id, &inc));
                }
            }
        }
        for l in &self.lods {
            facts.extend(self.screen(l.facts(x, &out, false)));
            if !inc.is_empty() {
                facts.extend(self.screen(l.facts(x, &inc, true)));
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
                    facts.extend(self.screen(seed.named(x, false)));
                    facts.extend(self.screen(seed.matches(line, false)));
                }
                Intent::CausesOf(x) => {
                    facts.extend(self.screen(seed.named(x, true)));
                    facts.extend(self.screen(seed.matches(line, true)));
                }
                Intent::Why(_) | Intent::Unknown(_) => facts.extend(self.screen(seed.matches(line, true))),
                _ => {}
            }
        }
        rank(merge(facts), &plan)
    }
}
