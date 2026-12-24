//! Fetches the links to WordNet that Wikidata itself states, and the dates the solar practice
//! graph's operators are checked against. Bounded, cached queries through the `wikidata` client.

use std::io;

use wikidata::fetch::{Cache, Endpoint};
use wikidata::sparql::{self, BATCH};

/// (property, its English label, which IDs it holds).
pub const WORDNET_IDS: [(&str, &str, &str); 2] = [("P8814", "WordNet 3.1 Synset ID", "wordnet31"), ("P5063", "Interlingual Index ID", "ili")];
pub const DATES_DIR: &str = "dates-v1";
pub const MERGED_DIR: &str = "keys/merged-v1";

/// Every statement of both properties: item, statement, ID. Returns the rows per property.
pub fn wordnet_ids(cache: &Cache, ep: &mut dyn Endpoint) -> io::Result<Vec<(&'static str, usize)>> {
    let mut out = Vec::new();
    for (p, label, _) in WORDNET_IDS {
        let (text, _) = cache.get(&format!("properties/{p}.tsv"), &sparql::root_check(p), ep)?;
        let found = sparql::rows(&text).first().and_then(|r| r.first().cloned()).unwrap_or_default();
        if found != label {
            return Err(io::Error::other(format!("{p} is labelled {found:?} on Wikidata, not {label:?}")));
        }
        let (text, _) = cache.get(&format!("keys/{p}.tsv"), &format!("SELECT ?item ?st ?id WHERE {{ ?item p:{p} ?st . ?st ps:{p} ?id ; wikibase:rank ?rank . FILTER(?rank != wikibase:DeprecatedRank) }}"), ep)?;
        out.push((p, sparql::rows(&text).len()));
    }
    Ok(out)
}

/// Only the names of the IT import's items, in the importer's own cache layout: it goes on from
/// there and doesn't ask again.
pub fn names(cache: &Cache, ep: &mut dyn Endpoint) -> io::Result<usize> {
    let list = std::fs::read_to_string(cache.path("items.txt"))?;
    let items: Vec<String> = list.lines().map(str::to_string).collect();
    for (n, chunk) in items.chunks(BATCH).enumerate() {
        cache.get(&format!("{}/{n:05}.tsv", sparql::LABELS_DIR), &sparql::labels(chunk), ep)?;
    }
    Ok(items.len())
}

/// Items that Wikidata has since merged into another one: old ID, new ID. Links made before a
/// merge still name the old one.
pub fn merged(items: &[String], cache: &Cache, ep: &mut dyn Endpoint) -> io::Result<()> {
    for (n, chunk) in items.chunks(BATCH).enumerate() {
        let list: Vec<String> = chunk.iter().map(|q| format!("wd:{q}")).collect();
        let q = format!("SELECT ?old ?new WHERE {{ VALUES ?old {{ {} }} ?old owl:sameAs ?new }}", list.join(" "));
        cache.get(&format!("{MERGED_DIR}/{n:05}.tsv"), &q, ep)?;
    }
    Ok(())
}

/// When each item began: inception, launch, start or the day it happened. Item, property, time.
pub fn dates(items: &[String], cache: &Cache, ep: &mut dyn Endpoint) -> io::Result<()> {
    for (n, chunk) in items.chunks(BATCH).enumerate() {
        let list: Vec<String> = chunk.iter().map(|q| format!("wd:{q}")).collect();
        let q = format!(
            "SELECT ?item ?prop ?time WHERE {{ VALUES ?item {{ {} }} VALUES (?prop ?p) {{ (\"P571\" wdt:P571) (\"P619\" wdt:P619) (\"P580\" wdt:P580) (\"P585\" wdt:P585) }} ?item ?p ?time . FILTER(isLiteral(?time)) }}",
            list.join(" ")
        );
        cache.get(&format!("{DATES_DIR}/{n:05}.tsv"), &q, ep)?;
    }
    Ok(())
}
