//! Web search as a bonus, off by default: used only when an answer would be "I don't know",
//! with a query made of the question's concept and nothing else. Providers are pluggable;
//! the two built in are Wikipedia and ArchWiki (repo admin: only these two for now). Each provider
//! reads at most one page per question, through the polite fetcher, with lead-sentence
//! extraction. Every query is shown and logged (`peeso-cli online log`).
//!
//! - Wikipedia: a title lookup. The title is the English Wikipedia sitelink of the concept's
//!   dominant sense when that sense is a Wikidata item; otherwise the name as a record writes
//!   it, as typed when typed with capitals, in title case (also without "the"), with a first
//!   capital only, then the all-capitals form for a short single word (`sites::titles`), at most
//!   three of them. Its robots.txt disallows `/w/` (the search API) for every agent, so the
//!   API is not used; `/wiki/` pages are allowed. A page reached at the concept's title is
//!   about the concept (Wikipedia redirects "Dhcp" there), so its facts take the concept as
//!   subject.
//! - ArchWiki: its MediaWiki API (`/api.php?action=opensearch`, allowed by its robots.txt);
//!   a hit is read only when its title is the concept itself (case aside), so translations
//!   ("Fail2ban (Magyar)") and sub-pages are not read.

use std::collections::HashSet;
use std::io;
use std::path::{Path, PathBuf};

use crate::disambig::{choose, is_disambiguation, listed};
use crate::extract::MainText;
use crate::fetch::{Fetcher, Refusal, split_url};
use crate::read::{PageResult, read_lead};
pub use crate::sites::{ArchWiki, Wikipedia, json_string_arrays, title_path, titles};

/// A page a provider proposes: its URL, and the subject its facts take when read.
pub struct Candidate {
    pub url: String,
    /// `Some(concept)` when the page is about the asked concept whatever its title.
    pub subject: Option<String>,
}

/// What one search is about. Only the name is ever sent to a site (as a title or a query).
#[derive(Clone, Debug, Default)]
pub struct Query {
    /// The name in lower case: what facts are kept under.
    pub concept: String,
    /// The name as the user typed it, capitals and all ("Tate McRae").
    pub typed: String,
    /// The name as a record writes it, when one has it.
    pub known: Option<String>,
    /// The dominant sense's English Wikipedia title (a Wikidata sitelink), if any.
    pub wikipedia_title: Option<String>,
    /// Words of the dominant sense's facts and of the question, for disambiguation pages.
    pub context: HashSet<String>,
}

impl Query {
    pub fn new(concept: &str) -> Self {
        Self { concept: concept.to_string(), typed: concept.to_string(), ..Self::default() }
    }
}

pub trait Provider: Send {
    /// The site's name as answers say it ("Wikipedia", "ArchWiki").
    fn name(&self) -> &'static str;
    /// Pages to try in order (the first one that gives facts is kept).
    fn candidates(&self, fetcher: &mut dyn Fetcher, query: &Query) -> Result<Vec<Candidate>, Refusal>;
}

/// Why a provider gave nothing, from the least telling to the most.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Miss {
    /// There is no page of that name.
    #[default]
    NoPage,
    /// Only a disambiguation page, and nothing on it fits.
    Unclear,
    /// The site's robots.txt doesn't allow reading the page.
    Blocked,
    /// A page is there, but its opening says nothing the rules can read.
    NoFacts,
    /// The site said "too many requests" and asked to wait.
    Busy,
    /// The site couldn't be reached, or answered with an error: it may be there another time.
    Unreached,
}

impl Miss {
    fn of(e: &Refusal) -> Self {
        match e {
            Refusal::Robots => Self::Blocked,
            Refusal::Busy(_) => Self::Busy,
            Refusal::Http(404 | 410) | Refusal::BadUrl | Refusal::NotHtml(_) => Self::NoPage,
            Refusal::TooBig | Refusal::Http(_) | Refusal::Network(_) | Refusal::RobotsUnread(_) => Self::Unreached,
        }
    }
}

/// What searching for one concept gave: per provider, the page read (if any) and its facts.
pub struct Found {
    pub provider: &'static str,
    pub result: Option<PageResult>,
    pub note: String,
    /// Why there is no result, when there is none.
    pub miss: Miss,
    /// A page may be there but couldn't be read now (the network, or too many requests).
    pub unreached: bool,
}

impl Found {
    fn missed(&mut self, miss: Miss, note: String) {
        self.miss = self.miss.max(miss);
        self.note = note;
    }
}

/// The search log next to the overlay: `online.hdc` → `online.hdc.search.log`.
pub fn log_path(overlay: &Path) -> PathBuf {
    PathBuf::from(format!("{}.search.log", overlay.display()))
}

fn gave(r: &PageResult) -> bool {
    !r.facts.is_empty() || !r.dated.is_empty()
}

/// Asks every provider about the query's concept, reads the first page that gives facts
/// (through one disambiguation page at most), and appends one log line per provider: date,
/// provider, query, outcome (with the disambiguation link chosen, if any).
pub fn search(providers: &[Box<dyn Provider>], fetcher: &mut dyn Fetcher, ex: &dyn MainText, q: &Query, today: &str, log: &Path) -> io::Result<Vec<Found>> {
    let query = q.concept.as_str();
    let mut out = Vec::new();
    for p in providers {
        let mut found = Found { provider: p.name(), result: None, note: "no page".into(), miss: Miss::NoPage, unreached: false };
        read_pages(p.as_ref(), fetcher, ex, q, today, &mut found);
        found.unreached = found.result.is_none() && found.miss == Miss::Unreached;
        maintenance::append(log, &format!("{today}\t{}\t{query}\t{}", p.name(), found.note))?;
        out.push(found);
    }
    Ok(out)
}

/// One provider's candidate pages, until one gives facts.
fn read_pages(p: &dyn Provider, fetcher: &mut dyn Fetcher, ex: &dyn MainText, q: &Query, today: &str, found: &mut Found) {
    let query = q.concept.as_str();
    let cands = match p.candidates(fetcher, q) {
        Ok(c) => c,
        Err(e) => return found.missed(Miss::of(&e).max(Miss::Unreached), format!("search failed: {e}")),
    };
    for c in cands.iter().take(3) {
        let mut page = match fetcher.fetch(&c.url) {
            Ok(page) => page,
            // "Too many requests": nothing more is asked of that site now.
            Err(e @ Refusal::Busy(_)) => return found.missed(Miss::Busy, format!("{}: {e}", c.url)),
            Err(e) => {
                found.missed(Miss::of(&e), format!("{}: {e}", c.url));
                continue;
            }
        };
        let mut subject = c.subject.clone();
        let mut via = String::new();
        let html = String::from_utf8_lossy(&page.html).into_owned();
        if is_disambiguation(&html) {
            let site = split_url(&c.url).map(|s| s.0).unwrap_or_default();
            let links = listed(&html, &site);
            let Some((pick, shared)) = choose(&links, &q.context, query) else {
                return found.missed(Miss::Unclear, format!("disambiguation page {} ({} links): none matches the sense or question, so I don't know", c.url, links.len()));
            };
            via = format!("disambiguation page {}: chose \"{}\" ({shared} shared words of {} links); ", c.url, pick.title, links.len());
            match fetcher.fetch(&pick.url) {
                Ok(next) => page = next,
                Err(e) => return found.missed(Miss::of(&e), format!("{via}{}: {e}", pick.url)),
            }
            subject = Some(query.to_string());
        }
        let r = read_lead(&page, ex, today, subject.as_deref());
        if gave(&r) {
            found.note = format!("{via}{} facts from {}", r.facts.len() + r.dated.len(), page.url);
            found.result = Some(r);
            return;
        }
        found.missed(Miss::NoFacts, format!("{via}no lead facts at {}", page.url));
        if !via.is_empty() {
            return;
        }
    }
}
