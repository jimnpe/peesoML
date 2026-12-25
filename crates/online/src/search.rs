//! Web search as a bonus, off by default: used only when an answer would be "I don't know",
//! with a query made of the question's concept and nothing else. Providers are pluggable;
//! the two built in are Wikipedia and ArchWiki (repo admin: only these two for now). Each provider
//! reads at most one page per question, through the polite fetcher, with lead-sentence
//! extraction. Every query is shown and logged (`peeso-cli online log`).
//!
//! - Wikipedia: a title lookup. The title is the English Wikipedia sitelink of the concept's
//!   dominant sense when that sense is a Wikidata item; otherwise `/wiki/<Concept>`, then the
//!   all-capitals form for a short single word. Its robots.txt disallows `/w/` (the search API) for every agent, so the
//!   API is not used; `/wiki/` pages are allowed. A page reached at the concept's title is
//!   about the concept (Wikipedia redirects "Dhcp" there), so its facts take the concept as
//!   subject.
//! - ArchWiki: its MediaWiki API (`/api.php?action=opensearch`, allowed by its robots.txt);
//!   a hit is read only when its title is the concept itself (case aside), so translations
//!   ("Fail2ban (Magyar)") and sub-pages are not read.

use std::collections::HashSet;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use crate::disambig::{choose, is_disambiguation, listed};
use crate::extract::MainText;
use crate::fetch::{Fetcher, Refusal, split_url};
use crate::read::{PageResult, read_lead};

/// A page a provider proposes: its URL, and the subject its facts take when read.
pub struct Candidate {
    pub url: String,
    /// `Some(concept)` when the page is about the asked concept whatever its title.
    pub subject: Option<String>,
}

/// What one search is about. Only `concept` is ever sent to a site (as a title or a query).
pub struct Query {
    pub concept: String,
    /// The dominant sense's English Wikipedia title (a Wikidata sitelink), if any.
    pub wikipedia_title: Option<String>,
    /// Words of the dominant sense's facts and of the question, for disambiguation pages.
    pub context: HashSet<String>,
}

impl Query {
    pub fn new(concept: &str) -> Self {
        Self { concept: concept.to_string(), wikipedia_title: None, context: HashSet::new() }
    }
}

pub trait Provider: Send {
    /// The site's name as answers say it ("Wikipedia", "ArchWiki").
    fn name(&self) -> &'static str;
    /// Pages to try in order (the first one that gives facts is kept).
    fn candidates(&self, fetcher: &mut dyn Fetcher, query: &Query) -> Result<Vec<Candidate>, Refusal>;
}

/// Path-safe form of a page title (spaces as `_`, the rest percent-encoded).
pub fn title_path(title: &str) -> String {
    title
        .replace(' ', "_")
        .bytes()
        .map(|b| if b.is_ascii_alphanumeric() || b"_-.()".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") })
        .collect()
}

pub struct Wikipedia;

impl Provider for Wikipedia {
    fn name(&self) -> &'static str {
        "Wikipedia"
    }

    fn candidates(&self, _: &mut dyn Fetcher, q: &Query) -> Result<Vec<Candidate>, Refusal> {
        let query = q.concept.as_str();
        if let Some(title) = &q.wikipedia_title {
            return Ok(vec![Candidate { url: format!("https://en.wikipedia.org/wiki/{}", title_path(title)), subject: Some(query.to_string()) }]);
        }
        let mut c = query.chars();
        let first = c.next().map(|f| f.to_uppercase().chain(c).collect::<String>()).unwrap_or_default();
        let mut titles = vec![first];
        if !query.contains(' ') && query.len() <= 5 && query.chars().all(|ch| ch.is_ascii_alphanumeric()) {
            titles.push(query.to_uppercase());
        }
        titles.dedup();
        Ok(titles.iter().map(|t| Candidate { url: format!("https://en.wikipedia.org/wiki/{}", title_path(t)), subject: Some(query.to_string()) }).collect())
    }
}

pub struct ArchWiki;

impl Provider for ArchWiki {
    fn name(&self) -> &'static str {
        "ArchWiki"
    }

    fn candidates(&self, fetcher: &mut dyn Fetcher, q: &Query) -> Result<Vec<Candidate>, Refusal> {
        let query = q.concept.as_str();
        let url = format!("https://wiki.archlinux.org/api.php?action=opensearch&format=json&namespace=0&limit=5&search={}", title_path(query));
        let page = fetcher.fetch_json(&url)?;
        let arrays = json_string_arrays(&String::from_utf8_lossy(&page.html));
        let (titles, urls) = (arrays.first().cloned().unwrap_or_default(), arrays.get(2).cloned().unwrap_or_default());
        Ok(titles
            .iter()
            .zip(urls)
            .filter(|(t, _)| t.to_lowercase() == query) // exact: "Fail2ban (Magyar)" is a translation
            .map(|(_, url)| Candidate { url, subject: None })
            .collect())
    }
}

/// The string arrays inside an OpenSearch answer `["q", [titles], [descriptions], [urls]]`.
pub fn json_string_arrays(json: &str) -> Vec<Vec<String>> {
    let (mut out, mut depth, mut chars) = (Vec::new(), 0usize, json.chars());
    while let Some(c) = chars.next() {
        match c {
            '[' => {
                depth += 1;
                if depth == 2 {
                    out.push(Vec::new());
                }
            }
            ']' => depth = depth.saturating_sub(1),
            '"' => {
                let mut s = String::new();
                while let Some(c) = chars.next() {
                    match c {
                        '"' => break,
                        '\\' => match chars.next() {
                            Some('u') => {
                                let hex: String = chars.by_ref().take(4).collect();
                                s.extend(u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32));
                            }
                            Some('n') => s.push('\n'),
                            Some('t') => s.push('\t'),
                            Some(o) => s.push(o),
                            None => {}
                        },
                        _ => s.push(c),
                    }
                }
                if depth == 2
                    && let Some(last) = out.last_mut()
                {
                    last.push(s);
                }
            }
            _ => {}
        }
    }
    out
}

/// What searching for one concept gave: per provider, the page read (if any) and its facts.
pub struct Found {
    pub provider: &'static str,
    pub result: Option<PageResult>,
    pub note: String,
    /// A page may be there but couldn't be read now (the network, or too many requests).
    pub unreached: bool,
}

/// The search log next to the overlay: `online.hdc` → `online.hdc.search.log`.
pub fn log_path(overlay: &Path) -> PathBuf {
    PathBuf::from(format!("{}.search.log", overlay.display()))
}

/// Asks every provider about the query's concept, reads the first page that gives facts
/// (through one disambiguation page at most), and appends one log line per provider: date,
/// provider, query, outcome (with the disambiguation link chosen, if any).
pub fn search(providers: &[Box<dyn Provider>], fetcher: &mut dyn Fetcher, ex: &dyn MainText, q: &Query, today: &str, log: &Path) -> io::Result<Vec<Found>> {
    let query = q.concept.as_str();
    let mut out = Vec::new();
    for p in providers {
        let mut found = Found { provider: p.name(), result: None, note: "no page".into(), unreached: false };
        match p.candidates(fetcher, q) {
            Err(e) => {
                found.unreached = true;
                found.note = format!("search failed: {e}");
            }
            Ok(cands) => {
                for c in cands.iter().take(3) {
                    match fetcher.fetch(&c.url) {
                        Ok(mut page) => {
                            let mut subject = c.subject.clone();
                            let mut via = String::new();
                            let html = String::from_utf8_lossy(&page.html).into_owned();
                            if is_disambiguation(&html) {
                                let site = split_url(&c.url).map(|s| s.0).unwrap_or_default();
                                let links = listed(&html, &site);
                                let Some((pick, shared)) = choose(&links, &q.context, query) else {
                                    found.note = format!("disambiguation page {} ({} links): none matches the sense or question, so I don't know", c.url, links.len());
                                    break;
                                };
                                via = format!("disambiguation page {}: chose \"{}\" ({shared} shared words of {} links); ", c.url, pick.title, links.len());
                                match fetcher.fetch(&pick.url) {
                                    Ok(next) => page = next,
                                    Err(e) => {
                                        found.unreached = !e.is_missing();
                                        found.note = format!("{via}{}: {e}", pick.url);
                                        break;
                                    }
                                }
                                subject = Some(query.to_string());
                            }
                            let r = read_lead(&page, ex, today, subject.as_deref());
                            if !r.facts.is_empty() {
                                found.note = format!("{via}{} facts from {}", r.facts.len(), page.url);
                                found.result = Some(r);
                                break;
                            }
                            found.note = format!("{via}no lead facts at {}", page.url);
                            if !via.is_empty() {
                                break;
                            }
                        }
                        Err(e) => {
                            found.unreached |= !e.is_missing();
                            found.note = format!("{}: {e}", c.url);
                        }
                    }
                }
            }
        }
        let mut f = std::fs::OpenOptions::new().create(true).append(true).open(log)?;
        writeln!(f, "{today}\t{}\t{query}\t{}", p.name(), found.note)?;
        out.push(found);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opensearch_and_titles() {
        let a = json_string_arrays(r#"["nfs",["NFS","NFS/Troubleshooting"],["",""],["https://wiki.archlinux.org/title/NFS","https://wiki.archlinux.org/title/NFS/Troubleshooting"]]"#);
        assert_eq!(a[0], ["NFS", "NFS/Troubleshooting"]);
        assert_eq!(a[2][0], "https://wiki.archlinux.org/title/NFS");
        assert_eq!(title_path("Usb flash drive"), "Usb_flash_drive");
        assert_eq!(title_path("C++"), "C%2B%2B");
        let c = Wikipedia.candidates(&mut NoNet, &Query::new("dhcp")).unwrap_or_default();
        assert_eq!(c.iter().map(|c| c.url.as_str()).collect::<Vec<_>>(), ["https://en.wikipedia.org/wiki/Dhcp", "https://en.wikipedia.org/wiki/DHCP"]);
        let q = Query { wikipedia_title: Some("Dynamic Host Configuration Protocol".into()), ..Query::new("dhcp") };
        let c = Wikipedia.candidates(&mut NoNet, &q).unwrap_or_default();
        assert_eq!(c.iter().map(|c| c.url.as_str()).collect::<Vec<_>>(), ["https://en.wikipedia.org/wiki/Dynamic_Host_Configuration_Protocol"]);
    }

    struct NoNet;
    impl Fetcher for NoNet {
        fn fetch(&mut self, _: &str) -> Result<crate::fetch::Page, Refusal> {
            Err(Refusal::Network("offline".into()))
        }
    }
}
