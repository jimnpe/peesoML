//! The only networked step: bounded Wikidata queries through the `wikidata` crate's client (one
//! every 5 seconds, cached, a clear User-Agent). The USGS files are plain downloads and are
//! fetched by `docker/peeso-base.sh`, not here.

use std::collections::BTreeSet;
use std::fs;
use std::io;

use wikidata::Root;
use wikidata::fetch::{Cache, Endpoint};
use wikidata::sparql::{self, BATCH};

use crate::props::{Kind, PROPERTIES};

pub const LINKS_DIR: &str = "links-v1";
pub const NUMBERS_DIR: &str = "numbers-v1";
pub const TEXTS_DIR: &str = "texts-v1";
/// Surface features need at least this many sitelinks.
pub const FEATURE_SITELINKS: u32 = 2;

/// Asteroids need this many. Bots wrote short articles on tens of thousands of them, so a lower
/// bar would let in mostly unnamed rocks.
pub const ASTEROID_SITELINKS: u32 = 30;

const RANK: &str = "?st wikibase:rank ?rank . FILTER(?rank != wikibase:DeprecatedRank)";

fn values(items: &[String]) -> String {
    items.iter().map(|q| format!("wd:{q}")).collect::<Vec<_>>().join(" ")
}

fn props(want: impl Fn(Kind) -> bool, via: &str) -> String {
    let list: Vec<String> = PROPERTIES.iter().filter(|p| want(p.2)).map(|(p, _, _)| format!("(\"{p}\" p:{p} {via}:{p})")).collect();
    format!("VALUES (?prop ?p ?ps) {{ {} }}", list.join(" "))
}

/// Named features on any body but Earth (Q2).
fn features() -> String {
    format!(
        "SELECT DISTINCT ?item WHERE {{ ?item wdt:P376 ?body ; wikibase:sitelinks ?n . FILTER(?n >= {FEATURE_SITELINKS}) FILTER(?body != wd:Q2) }} ORDER BY ?item LIMIT {}",
        sparql::MEMBER_LIMIT
    )
}

/// Asteroids by their own class (Q3863) only: walking its subclasses as well, as the importer's
/// member query does, times out on the million asteroids Wikidata has.
fn asteroids() -> String {
    format!(
        "SELECT DISTINCT ?item WHERE {{ ?item wdt:P31 wd:Q3863 ; wikibase:sitelinks ?n . FILTER(?n >= {ASTEROID_SITELINKS}) }} ORDER BY ?item LIMIT {}",
        sparql::MEMBER_LIMIT
    )
}

fn labels_of_properties() -> String {
    let list: Vec<String> = PROPERTIES.iter().map(|p| format!("wd:{}", p.0)).collect();
    format!("SELECT ?p ?l WHERE {{ VALUES ?p {{ {} }} ?p rdfs:label ?l . FILTER(LANG(?l) = \"en\") }}", list.join(" "))
}

fn links(items: &[String]) -> String {
    format!(
        "SELECT ?item ?prop ?st ?value ?vlabel ?vlang WHERE {{ VALUES ?item {{ {} }} {} ?item ?p ?st . ?st ?ps ?value . {RANK} FILTER(isIRI(?value)) ?value rdfs:label ?vlabel . BIND(LANG(?vlabel) AS ?vlang) FILTER(?vlang IN (\"en\", \"mul\")) }}",
        values(items),
        props(|k| matches!(k, Kind::Link(..)), "ps")
    )
}

fn numbers(items: &[String]) -> String {
    format!(
        "SELECT ?item ?prop ?st ?amount ?unit WHERE {{ VALUES ?item {{ {} }} {} ?item ?p ?st . ?st ?ps ?v . {RANK} ?v wikibase:quantityAmount ?amount ; wikibase:quantityUnit ?unit . }}",
        values(items),
        props(|k| matches!(k, Kind::Number(_)), "psv")
    )
}

fn texts(items: &[String]) -> String {
    format!(
        "SELECT ?item ?prop ?st ?value WHERE {{ VALUES ?item {{ {} }} {} ?item ?p ?st . ?st ?ps ?value . {RANK} FILTER(isLiteral(?value)) }}",
        values(items),
        props(|k| matches!(k, Kind::Alias | Kind::Point | Kind::Key(_)), "ps")
    )
}

/// Checks every root and property against its English label, lists the members, then fetches
/// their names, links, numbers and texts. Returns the number of items.
pub fn fetch(roots: &[Root], cache: &Cache, ep: &mut dyn Endpoint) -> io::Result<usize> {
    let (text, _) = cache.get("properties.tsv", &labels_of_properties(), ep)?;
    let found = sparql::rows(&text);
    for (p, label, _) in PROPERTIES {
        let on = found.iter().find(|r| r.len() == 2 && r[0] == p).map_or("", |r| r[1].as_str());
        if on != label {
            return Err(io::Error::other(format!("{p} is labelled {on:?} on Wikidata, not {label:?}: fix props.rs")));
        }
    }
    let mut items = BTreeSet::new();
    let mut add = |text: &str| items.extend(sparql::rows(text).into_iter().filter_map(|r| r.into_iter().next()).filter(|q| sparql::is_qid(q)));
    for r in roots.iter().filter(|r| !r.exclude) {
        let (text, _) = cache.get(&format!("roots/{}.tsv", r.qid), &sparql::root_check(&r.qid), ep)?;
        let label = sparql::rows(&text).first().and_then(|row| row.first().cloned()).unwrap_or_default();
        if !label.eq_ignore_ascii_case(&r.label) {
            return Err(io::Error::other(format!("{} is labelled {label:?} on Wikidata, not {:?}: fix the roots file", r.qid, r.label)));
        }
        let (text, _) = cache.get(&format!("members/{}.tsv", r.qid), &sparql::members(&r.qid, r.min_sitelinks), ep)?;
        add(&text);
    }
    add(&cache.get("members/features.tsv", &features(), ep)?.0);
    add(&cache.get("members/asteroids.tsv", &asteroids(), ep)?.0);
    // The list is fixed once written, so the batches stay the same when a fetch is resumed.
    let list = cache.path("items.txt");
    let items: Vec<String> = match fs::read_to_string(&list) {
        Ok(t) if wikidata::is_qid_list(&t) => t.lines().map(str::to_string).collect(),
        _ => {
            let items: Vec<String> = items.into_iter().collect();
            fs::write(&list, items.join("\n"))?;
            items
        }
    };
    let batches = items.len().div_ceil(BATCH);
    for (n, chunk) in items.chunks(BATCH).enumerate() {
        cache.get(&format!("{}/{n:05}.tsv", sparql::LABELS_DIR), &sparql::labels(chunk), ep)?;
        cache.get(&format!("{LINKS_DIR}/{n:05}.tsv"), &links(chunk), ep)?;
        cache.get(&format!("{NUMBERS_DIR}/{n:05}.tsv"), &numbers(chunk), ep)?;
        cache.get(&format!("{TEXTS_DIR}/{n:05}.tsv"), &texts(chunk), ep)?;
        eprintln!("  batch {}/{batches}", n + 1);
    }
    Ok(items.len())
}
