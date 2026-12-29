//! One page through the pipeline: main text and metadata, sentences, pattern rules, concepts,
//! records for the quarantine. The page's bytes and text are dropped when this returns.

use std::time::Instant;

use wonder::encode::memory::ConceptMemory;

use crate::concepts::concept;
use crate::words::WordClasses;
use crate::extract::MainText;
use crate::fetch::{Page, split_url};
use crate::dated::{Dated, OPENING, dated};
use crate::infobox;
use crate::lead::{clean_title, lead, lead_facts, lead_site, opening};
use crate::patterns::{raw_facts, sentences};
use crate::store::Record;

/// A licence the site states for all its pages, used only when the page itself names none.
pub fn site_licence(url: &str) -> Option<&'static str> {
    let host = split_url(url)?.0;
    let host = host.split("://").nth(1)?;
    if host.ends_with(".wikipedia.org") {
        Some("CC BY-SA 4.0")
    } else if host == "wiki.archlinux.org" {
        Some("GFDL 1.3 or later")
    } else {
        None
    }
}

/// What reading one page gave.
#[derive(Debug, Default)]
pub struct PageResult {
    pub url: String,
    pub title: String,
    pub site: String,
    pub licence: String,
    pub extracted: bool,
    pub text_chars: usize,
    pub sentences: usize,
    pub rule_hits: usize,
    /// Not a lead site and the general patterns are off: nothing was read for facts.
    pub skipped: bool,
    /// (record, rule, subject span, object span) — spans for checking only, never stored.
    pub facts: Vec<(Record, &'static str, String, String)>,
    /// Dates, places and makers the opening sentences give (kept apart, see `notes`).
    pub dated: Vec<Dated>,
    pub millis: f64,
}

/// How facts are found. The six general patterns are off by default (DECISIONS 2026-12-19:
/// none reached 50% on held-out pages); lead-sentence extraction is the default.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// Wikipedia and ArchWiki lead sentences only; other sites are skipped.
    Lead,
    /// The general patterns over every sentence of any site (off unless asked for).
    General,
}

pub fn read_page(page: &Page, ex: &dyn MainText, memory: &mut ConceptMemory, classes: &WordClasses, fetched: &str, mode: Mode) -> PageResult {
    let start = Instant::now();
    let mut r = PageResult { url: page.url.clone(), ..PageResult::default() };
    let Some(doc) = ex.extract(&page.html, &page.url) else {
        r.millis = start.elapsed().as_secs_f64() * 1e3;
        return r;
    };
    fill(&mut r, &doc, &page.url);
    if mode == Mode::Lead {
        lead_into(&mut r, &doc.text, fetched, None);
        boxed_into(&mut r, page);
        drop(doc);
        r.millis = start.elapsed().as_secs_f64() * 1e3;
        return r;
    }
    let all = sentences(&doc.text);
    r.sentences = all.len();
    for s in &all {
        for f in raw_facts(s) {
            r.rule_hits += 1;
            let (Some(from), Some(to)) = (concept(memory, classes, &f.x, f.x_side), concept(memory, classes, &f.y, f.y_side)) else { continue };
            if from == to {
                continue;
            }
            let rec = record(&r, fetched, from, f.relation, to);
            if !r.facts.iter().any(|(o, ..)| o.from == rec.from && o.to == rec.to && o.relation == rec.relation) {
                r.facts.push((rec, f.rule, f.x.join(" "), f.y.join(" ")));
            }
        }
    }
    drop(doc);
    r.millis = start.elapsed().as_secs_f64() * 1e3;
    r
}

/// Lead-sentence facts of an extracted page into `r`. `subject` overrides the title's subject
/// (a Wikipedia page reached through a redirect from the asked concept is about that concept).
fn lead_into(r: &mut PageResult, text: &str, fetched: &str, subject: Option<&str>) {
    r.skipped = !lead_site(&r.url);
    let Some(subject) = subject.map(str::to_string).or_else(|| clean_title(&r.title)) else { return };
    if r.skipped {
        return;
    }
    r.dated = dated(&opening(text, OPENING), &subject);
    let all = lead(text);
    r.sentences = all.len();
    for f in all.iter().flat_map(|s| lead_facts(s)) {
        r.rule_hits += 1;
        if f.object.to_lowercase() != subject {
            let rec = record(r, fetched, written(&r.title, &subject), f.relation, f.object.clone());
            if !r.facts.iter().any(|(o, ..)| o.key() == rec.key()) {
                r.facts.push((rec, f.rule, subject.clone(), f.object));
            }
        }
    }
}

/// The subject as the page's title writes it ("YouTube"), when that is its title.
fn written(title: &str, subject: &str) -> String {
    let t = [" - Wikipedia", " - ArchWiki"].iter().find_map(|s| title.strip_suffix(s)).unwrap_or(title).trim();
    // One capital at the start is the title's own ("Computer worm").
    let own = t.to_lowercase() == subject && t.chars().skip(1).any(char::is_uppercase);
    if own { t.to_string() } else { subject.to_string() }
}

/// Lead-sentence reading alone (no matcher needed): what search uses.
pub fn read_lead(page: &Page, ex: &dyn MainText, fetched: &str, subject: Option<&str>) -> PageResult {
    let start = Instant::now();
    let mut r = PageResult { url: page.url.clone(), ..PageResult::default() };
    if let Some(doc) = ex.extract(&page.html, &page.url) {
        fill(&mut r, &doc, &page.url);
        lead_into(&mut r, &doc.text, fetched, subject);
        boxed_into(&mut r, page);
    }
    r.millis = start.elapsed().as_secs_f64() * 1e3;
    r
}

/// A Wikipedia page's box (`infobox`) into `r`, beside what its opening sentences gave.
fn boxed_into(r: &mut PageResult, page: &Page) {
    let wikipedia = split_url(&page.url).is_some_and(|(host, _)| host.ends_with(".wikipedia.org"));
    if wikipedia && !r.skipped && clean_title(&r.title).is_some() {
        r.dated = with_box(infobox::facts(&String::from_utf8_lossy(&page.html)), std::mem::take(&mut r.dated));
    }
}

/// The box's facts first; the opening sentences add only what the box doesn't say of that kind
/// (a box with dates of beginning gives them all, with their labels).
fn with_box(boxed: Vec<Dated>, lead: Vec<Dated>) -> Vec<Dated> {
    let mut out = boxed;
    let given: Vec<_> = out.iter().map(|d| d.prop).collect();
    out.extend(lead.into_iter().filter(|d| !given.contains(&d.prop)));
    out
}

fn fill(r: &mut PageResult, doc: &crate::extract::Extracted, url: &str) {
    r.extracted = true;
    r.text_chars = doc.text.chars().count();
    r.title = doc.title.clone().unwrap_or_else(|| url.to_string());
    r.site = doc.site.clone().or_else(|| split_url(url).map(|s| s.0)).unwrap_or_default();
    r.licence = doc.licence.clone().or_else(|| site_licence(url).map(str::to_string)).unwrap_or_else(|| "unknown".into());
}

fn record(r: &PageResult, fetched: &str, from: String, relation: storage_mmap::Relation, to: String) -> Record {
    Record {
        id: 0,
        date: fetched.into(),
        approved: false,
        from,
        relation,
        to,
        url: r.url.clone(),
        title: r.title.clone(),
        site: r.site.clone(),
        fetched: fetched.into(),
        licence: r.licence.clone(),
    }
}
