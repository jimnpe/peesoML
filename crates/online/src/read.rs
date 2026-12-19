//! One page through the pipeline: main text and metadata, sentences, pattern rules, concepts,
//! records for the quarantine. The page's bytes and text are dropped when this returns.

use std::time::Instant;

use wonder::encode::memory::ConceptMemory;

use crate::concepts::concept;
use crate::words::WordClasses;
use crate::extract::MainText;
use crate::fetch::{Page, split_url};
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
    /// (record, rule, subject span, object span) — spans for checking only, never stored.
    pub facts: Vec<(Record, &'static str, String, String)>,
    pub millis: f64,
}

pub fn read_page(page: &Page, ex: &dyn MainText, memory: &mut ConceptMemory, classes: &WordClasses, fetched: &str) -> PageResult {
    let start = Instant::now();
    let mut r = PageResult { url: page.url.clone(), ..PageResult::default() };
    let Some(doc) = ex.extract(&page.html, &page.url) else {
        r.millis = start.elapsed().as_secs_f64() * 1e3;
        return r;
    };
    r.extracted = true;
    r.text_chars = doc.text.chars().count();
    r.title = doc.title.clone().unwrap_or_else(|| page.url.clone());
    r.site = doc.site.clone().or_else(|| split_url(&page.url).map(|s| s.0)).unwrap_or_default();
    r.licence = doc.licence.clone().or_else(|| site_licence(&page.url).map(str::to_string)).unwrap_or_else(|| "unknown".into());
    let all = sentences(&doc.text);
    r.sentences = all.len();
    for s in &all {
        for f in raw_facts(s) {
            r.rule_hits += 1;
            let (Some(from), Some(to)) = (concept(memory, classes, &f.x, f.x_side), concept(memory, classes, &f.y, f.y_side)) else { continue };
            if from == to {
                continue;
            }
            let rec = Record {
                id: 0,
                date: fetched.into(),
                approved: false,
                from,
                relation: f.relation,
                to,
                url: page.url.clone(),
                title: r.title.clone(),
                site: r.site.clone(),
                fetched: fetched.into(),
                licence: r.licence.clone(),
            };
            if !r.facts.iter().any(|(o, ..)| o.from == rec.from && o.to == rec.to && o.relation == rec.relation) {
                r.facts.push((rec, f.rule, f.x.join(" "), f.y.join(" ")));
            }
        }
    }
    drop(doc);
    r.millis = start.elapsed().as_secs_f64() * 1e3;
    r
}
