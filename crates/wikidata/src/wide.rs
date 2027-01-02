//! The wide import: well-known people, places, organisations and works of every field, with the
//! few properties that answer "when", "where", "who" and "how many". Items are taken by how many
//! Wikipedias write about them, one number of language links (or a few) per query, which the
//! service answers from an index; a class tree as in `fetch` would time out here.
//!
//! Nothing sensitive about people is asked for: no family, health, religion, ethnicity,
//! orientation or politics.

use std::collections::BTreeSet;
use fs_err as fs;
use std::io;

use crate::fetch::{Cache, Endpoint};
use crate::sparql::{is_qid, rows};

/// Fewest language links (Wikipedias and sister sites) an item needs.
pub const MIN_LINKS: u32 = 30;
/// No item has more.
const MOST_LINKS: u32 = 500;
/// The cache folder; the name changes whenever a query does.
pub const DIR: &str = "wide-v1";

/// The queries sent for each slice, by file name: the properties whose values are items. The
/// names of those values are asked for afterwards: with them the big slices run out of time.
const ITEMS: [(&str, &[&str]); 5] = [
    ("kinds", &["P31"]),
    ("birthplaces", &["P19"]),
    ("places", &["P131", "P17", "P30"]),
    ("makers", &["P36", "P50", "P112"]),
    // Headquarters, location, home venue.
    ("seats", &["P159", "P276", "P115"]),
];
const DATES: [&str; 2] = ["P569", "P570"];
/// Dissolved or abolished; end time.
const ENDS: [&str; 2] = ["P576", "P582"];
/// Statements that can have ended while their item goes on: a former capital.
const ENDING: [&str; 3] = ["P36", "P131", "P17"];
/// Seats and venues that were left.
const LEFT: [&str; 2] = ["P159", "P115"];

/// The numbers of language links asked for together: one at a time where there are many items.
/// The best known come first, so a fetch stopped halfway has them.
pub fn slices() -> Vec<(u32, u32)> {
    let mut out = Vec::new();
    let mut from = MIN_LINKS;
    while from < MOST_LINKS {
        let width = match from {
            0..60 => 1,
            60..100 => 5,
            100..200 => 20,
            _ => 100,
        };
        out.push((from, from + width - 1));
        from += width;
    }
    out.reverse();
    out
}

fn table(props: &[&str], value: &str) -> String {
    let rows: Vec<String> = props.iter().map(|p| format!("(\"{p}\" p:{p} {value}:{p})")).collect();
    format!("VALUES (?prop ?p ?v) {{ {} }}", rows.join(" "))
}

/// The mark in a query where a part of the items is picked.
const PART: &str = "#part";
/// A slice too big for one query is asked for in parts, by the last digit of the item ID.
const PARTS: [&str; 5] = ["\"0\", \"1\"", "\"2\", \"3\"", "\"4\", \"5\"", "\"6\", \"7\"", "\"8\", \"9\""];

fn whole(q: &str) -> String {
    q.replace(PART, "")
}

fn part(q: &str, digits: &str) -> String {
    q.replace(PART, &format!("FILTER(SUBSTR(STR(?item), STRLEN(STR(?item))) IN ({digits}))"))
}

/// The answer to a slice's query, in one piece or, when that runs out of time, in parts, each
/// cached on its own and then joined. Returns whether anything was asked.
fn get(cache: &Cache, rel: &str, q: &str, ep: &mut dyn Endpoint) -> io::Result<bool> {
    match cache.get(rel, &whole(q), ep) {
        Err(e) if e.kind() == io::ErrorKind::TimedOut && q.contains(PART) => {}
        answer => return Ok(answer?.1),
    }
    eprintln!("  {rel}: too big for one query, asking in {} parts", PARTS.len());
    let mut all = String::new();
    for (n, digits) in PARTS.iter().enumerate() {
        let (text, _) = cache.get(&format!("{rel}.{n}"), &part(q, digits), ep)?;
        // Every answer starts with the same line of column names.
        all.push_str(if all.is_empty() { &text } else { text.split_once('\n').map_or("", |t| t.1) });
    }
    cache.keep(rel, &all)?;
    for n in 0..PARTS.len() {
        fs::remove_file(cache.path(&format!("{rel}.{n}")))?;
    }
    Ok(true)
}

/// Every query of one slice: file name and SPARQL. Only the best-ranked statements are taken
/// (the current capital, the latest count), except for founding dates.
pub fn queries((from, to): (u32, u32)) -> Vec<(&'static str, String)> {
    let links: Vec<String> = (from..=to).map(|n| n.to_string()).collect();
    let items = format!("hint:Query hint:optimizer \"None\" . VALUES ?links {{ {} }} ?item wikibase:sitelinks ?links . {PART}", links.join(" "));
    let text = |p: &str| format!("SELECT ?item ?links ?text ?lang WHERE {{ {items} ?item {p} ?text . BIND(LANG(?text) AS ?lang) FILTER(?lang IN (\"en\", \"mul\")) }}");
    let mut out = vec![("labels", text("rdfs:label")), ("aliases", text("skos:altLabel"))];
    for (name, props) in ITEMS {
        out.push((name, format!("SELECT ?item ?prop ?st ?value WHERE {{ {items} {} ?item ?p ?st . ?st a wikibase:BestRank ; ?v ?value . FILTER(isIRI(?value)) }}", table(props, "ps"))));
    }
    let dates = |props: &[&str], rank: &str| format!("SELECT ?item ?prop ?st ?time ?precision ?calendar WHERE {{ {items} {} ?item ?p ?st . {rank} ?st ?v ?value . ?value wikibase:timeValue ?time ; wikibase:timePrecision ?precision ; wikibase:timeCalendarModel ?calendar . }}", table(props, "psv"));
    out.push(("dates", dates(&DATES, "?st a wikibase:BestRank .")));
    // Every founding date, not only the preferred one: when they differ, one alone would mislead.
    out.push(("founding", dates(&["P571"], "?st wikibase:rank ?rank . FILTER(?rank != wikibase:DeprecatedRank)")));
    out.push(("ended", dates(&ENDS, "?st a wikibase:BestRank .")));
    for (name, props) in [("until", &ENDING[..]), ("left", &LEFT[..])] {
        out.push((name, format!("SELECT ?item ?st ?time WHERE {{ {items} {} ?item ?p ?st . ?st a wikibase:BestRank ; ?v ?value ; pq:P582 ?time . }}", table(props, "ps"))));
    }
    // How each founder is meant ("founding member") and how many sources the statement gives.
    out.push(("founders", format!("SELECT ?item ?st ?role (COUNT(DISTINCT ?source) AS ?sources) WHERE {{ {items} ?item p:P112 ?st . ?st a wikibase:BestRank . OPTIONAL {{ ?st pq:P3831 ?r . ?r rdfs:label ?role . FILTER(LANG(?role) = \"en\") }} OPTIONAL {{ ?st prov:wasDerivedFrom ?source }} }} GROUP BY ?item ?st ?role")));
    out.push(("counts", format!("SELECT ?item ?st ?value ?time WHERE {{ {items} ?item p:P1082 ?st . ?st a wikibase:BestRank ; ps:P1082 ?value . OPTIONAL {{ ?st pq:P585 ?time }} }}")));
    out
}

/// Where a slice's answer is cached.
pub fn path((from, _): (u32, u32), name: &str) -> String {
    format!("{DIR}/{from:03}-{name}.tsv")
}

/// Names asked for in one query.
const NAMES: usize = 400;
/// The folder of the values' names: `item, name, language`.
pub const NAMES_DIR: &str = "wide-names-v1";

/// The folder of when the values ended: `item, property, statement, time, precision, calendar`.
pub const ENDS_DIR: &str = "wide-ends-v1";

/// The folder of the areas around small places: `item, kind, area, area's name, wider area's name`.
pub const AROUND_DIR: &str = "wide-around-v1";

/// The items that are only values of others, so that no slice has their name, in order; `of`:
/// the values of these files only.
pub fn nameless(cache: &Cache, of: &[&str]) -> io::Result<Vec<String>> {
    let (mut named, mut values) = (BTreeSet::new(), BTreeSet::new());
    for slice in slices() {
        named.extend(rows(&fs::read_to_string(cache.path(&path(slice, "labels")))?).into_iter().filter_map(|r| r.into_iter().next()));
        for name in of {
            values.extend(rows(&fs::read_to_string(cache.path(&path(slice, name)))?).into_iter().filter_map(|r| r.into_iter().nth(3)).filter(|v| is_qid(v)));
        }
    }
    Ok(values.difference(&named).cloned().collect())
}

/// Fetches every slice and name not in the cache yet: (queries sent, answered from the cache).
pub fn fetch(cache: &Cache, ep: &mut dyn Endpoint) -> io::Result<(usize, usize)> {
    let (mut sent, mut cached) = (0, 0);
    let mut get = |rel: &str, q: &str| get(cache, rel, q, ep).map(|asked| *(if asked { &mut sent } else { &mut cached }) += 1);
    let slices = slices();
    for (n, &slice) in slices.iter().enumerate() {
        for (name, q) in queries(slice) {
            get(&path(slice, name), &q)?;
        }
        eprintln!("  part {}/{} ({} to {} language links)", n + 1, slices.len(), slice.0, slice.1);
    }
    // The seats' values have batches of their own, so that the others stay as they were cached.
    let (seats, others): (Vec<&str>, Vec<&str>) = ITEMS.iter().map(|i| i.0).partition(|n| *n == "seats");
    let first = nameless(cache, &others)?;
    let second: Vec<String> = nameless(cache, &seats)?.into_iter().filter(|q| first.binary_search(q).is_err()).collect();
    for (prefix, list) in [("", first), ("s", second)] {
        let parts = list.len().div_ceil(NAMES);
        for (n, chunk) in list.chunks(NAMES).enumerate() {
            let items: Vec<String> = chunk.iter().map(|q| format!("wd:{q}")).collect();
            let q = format!("SELECT ?item ?text ?lang WHERE {{ VALUES ?item {{ {} }} ?item rdfs:label ?text . BIND(LANG(?text) AS ?lang) FILTER(?lang IN (\"en\", \"mul\")) }}", items.join(" "));
            get(&format!("{NAMES_DIR}/{prefix}{n:04}.tsv"), &q)?;
            eprintln!("  names {}/{parts}", n + 1);
        }
    }
    let places = self::nameless(cache, &["places"])?;
    let parts = places.len().div_ceil(NAMES);
    for (n, chunk) in places.chunks(NAMES).enumerate() {
        let items: Vec<String> = chunk.iter().map(|q| format!("wd:{q}")).collect();
        let q = format!("SELECT ?item ?prop ?st ?time ?precision ?calendar WHERE {{ VALUES ?item {{ {} }} {} ?item ?p ?st . ?st a wikibase:BestRank ; ?v ?value . ?value wikibase:timeValue ?time ; wikibase:timePrecision ?precision ; wikibase:timeCalendarModel ?calendar . }}", items.join(" "), table(&ENDS, "psv"));
        get(&format!("{ENDS_DIR}/{n:04}.tsv"), &q)?;
        eprintln!("  ends {}/{parts}", n + 1);
    }
    // Birthplaces, seats and venues are often too small to have a page in many languages.
    let small = self::nameless(cache, &["birthplaces", "seats"])?;
    let parts = small.len().div_ceil(NAMES);
    for (n, chunk) in small.chunks(NAMES).enumerate() {
        let items: Vec<String> = chunk.iter().map(|q| format!("wd:{q}")).collect();
        let name = |of: &str| format!("?{of} rdfs:label ?{of}_name . FILTER(LANG(?{of}_name) = \"en\")");
        let q = format!("SELECT ?item ?kind_name ?area ?area_name ?wider_name WHERE {{ VALUES ?item {{ {} }} OPTIONAL {{ ?item wdt:P31 ?kind . {} }} ?item wdt:P131 ?area . {} OPTIONAL {{ ?area wdt:P131 ?wider . {} }} }}", items.join(" "), name("kind"), name("area"), name("wider"));
        get(&format!("{AROUND_DIR}/{n:04}.tsv"), &q)?;
        eprintln!("  around {}/{parts}", n + 1);
    }
    Ok((sent, cached))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn never_asks_for_what_is_never_said() {
        let list = include_str!("../../../data/wikidata/never-say.tsv");
        let asked: Vec<String> = queries((30, 30)).into_iter().map(|q| q.1).collect();
        for p in list.lines().filter_map(|l| l.split('\t').next()).filter(|p| p.starts_with('P')) {
            assert!(!asked.iter().any(|q| q.contains(&format!(":{p} "))), "{p}");
        }
    }
}
