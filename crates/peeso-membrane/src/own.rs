//! peesoML's own sources, read as entries: ConceptNet, Wikidata, the dictionary, the IT pack and
//! the drive facts. Personal memories are never read here.

use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::{self, BufRead, BufReader, Write};
use std::path::Path;

use flate2::read::MultiGzDecoder;
use wikidata::sparql::{LABELS_DIR, is_qid};

use crate::names::{Entries, Entry, key};
use crate::solar_wikidata::read_rows;

/// Links that leave ConceptNet: (its URI, "wikidata" or "wordnet31", ID there, credit).
pub type Outside = (String, String, String, String);

/// Streams the ConceptNet dump once and keeps its links to Wikidata and WordNet 3.1 for English.
/// ("Same as" links to other dictionaries only repeat the word itself.)
pub fn conceptnet_links(dump: &Path, out: &Path) -> io::Result<usize> {
    let mut w = io::BufWriter::new(File::create(out)?);
    let mut n = 0;
    for line in BufReader::new(MultiGzDecoder::new(File::open(dump)?)).lines() {
        let line = line?;
        let c: Vec<&str> = line.splitn(5, '\t').collect();
        let [_, "/r/ExternalURL", from, to, info] = c[..] else { continue };
        if !from.starts_with("/c/en/") {
            continue;
        }
        let (whose, id) = if let Some(q) = to.strip_prefix("http://wikidata.dbpedia.org/resource/") {
            ("wikidata", q.to_string())
        } else if let Some(id) = to.strip_prefix("http://wordnet-rdf.princeton.edu/wn31/").and_then(wordnet31) {
            ("wordnet31", id)
        } else {
            continue;
        };
        let dataset = info.split("\"dataset\": \"").nth(1).and_then(|r| r.split('"').next()).unwrap_or("unknown");
        writeln!(w, "{from}\t{whose}\t{id}\tConceptNet {dataset}")?;
        n += 1;
    }
    w.flush()?;
    Ok(n)
}

/// `102086723-n` → `02086723-n`: the leading digit repeats the part of speech. A satellite
/// adjective (`s`) is an adjective (`a`).
fn wordnet31(id: &str) -> Option<String> {
    let id = id.get(1..)?;
    (id.len() == 10).then(|| id.replace("-s", "-a"))
}

/// ConceptNet's linked entries whose word is in peeso's ConceptNet image (`<image>.names`), or,
/// with `inside` false, only those the image leaves out. Returns them with their links and how
/// many links were of the other kind.
pub fn conceptnet(links: &Path, image_names: &Path, inside: bool) -> io::Result<(Entries, Vec<Outside>, usize)> {
    let words: HashSet<String> = fs::read_to_string(image_names)?.lines().filter_map(|l| l.split('\t').nth(1)).map(str::to_string).collect();
    let (mut entries, mut kept, mut left_out) = (Entries::default(), Vec::new(), 0);
    for line in fs::read_to_string(links)?.lines() {
        let c: Vec<&str> = line.split('\t').collect();
        let [uri, whose, id, credit] = c[..] else { continue };
        let mut parts = uri.split('/').skip(3);
        let word = parts.next().unwrap_or("").replace('_', " ");
        if words.contains(&word) != inside {
            left_out += 1;
            continue;
        }
        let sense: Vec<&str> = parts.filter(|p| !matches!(*p, "wn" | "wp")).collect();
        let shown = if sense.is_empty() { word.clone() } else { format!("{word} ({})", sense.join(", ").replace('_', " ")) };
        entries.add(Entry { id: uri.into(), shown, names: vec![key(&word)], ..Entry::default() });
        kept.push((uri.into(), whose.into(), id.into(), credit.into()));
    }
    entries.index();
    Ok((entries, kept, left_out))
}

pub(crate) fn attr<'a>(line: &'a str, name: &str) -> Option<&'a str> {
    line.split(&format!(" {name}=\"")).nth(1)?.split('"').next()
}

fn plain(s: &str) -> String {
    s.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&amp;", "&")
}

/// The dictionary's meanings with their IDs, from Open English WordNet's XML, and the
/// interlingual ID → meaning table. Only meanings that peeso's own dictionary file has are kept
/// (it leaves labelled senses out); returns how many were not.
pub fn dictionary(xml: &Path, ours: &Path) -> io::Result<(Entries, HashMap<String, String>, usize)> {
    // Word and the start of its definition → uses in tagged text.
    let start = |d: &str| key(d).chars().take(60).collect::<String>();
    let ours: HashMap<(String, String), i64> = fs::read_to_string(ours)?
        .lines()
        .filter_map(|l| {
            let c: Vec<&str> = l.split('\t').collect();
            let [word, _, uses, definition] = c[..] else { return None };
            Some(((key(word), start(definition)), uses.parse().ok()?))
        })
        .collect();
    let (mut word, mut words) = (String::new(), HashMap::<String, Vec<String>>::new());
    let (mut entries, mut by_ili, mut left_out) = (Entries::default(), HashMap::new(), 0);
    let (mut id, mut ili) = (String::new(), String::new());
    for line in BufReader::new(MultiGzDecoder::new(File::open(xml)?)).lines() {
        let line = line?;
        let line = line.trim_start();
        if line.starts_with("<Lemma ") {
            word = attr(line, "writtenForm").map(plain).unwrap_or_default();
        } else if line.starts_with("<Sense ") {
            words.entry(attr(line, "synset").unwrap_or("").into()).or_default().push(word.clone());
        } else if line.starts_with("<Synset ") {
            (id, ili) = (attr(line, "id").unwrap_or("").into(), attr(line, "ili").unwrap_or("").into());
        } else if let Some(d) = line.strip_prefix("<Definition>") {
            let d = plain(d.split("</Definition>").next().unwrap_or(d));
            let Some(all) = words.get(&id) else { continue };
            // A gloss with examples after it is cut where the dictionary cuts it, hence the start.
            let uses: Vec<(&String, i64)> = all.iter().filter_map(|w| ours.get(&(key(w), start(&d))).map(|u| (w, *u))).collect();
            if uses.is_empty() {
                left_out += 1;
                continue;
            }
            let short = id.trim_start_matches("oewn-").replace("-s", "-a");
            by_ili.insert(ili.clone(), short.clone());
            let first = uses[0].0;
            entries.add(Entry { id: short, shown: format!("{first}: {d}"), names: uses.iter().map(|u| key(u.0)).collect(), others: Vec::new(), known: uses.iter().map(|u| u.1).max().unwrap_or(0) });
        }
    }
    entries.index();
    Ok((entries, by_ili, left_out))
}

/// peeso's Wikidata: the items of the IT import's cache and of the almanac.
pub fn wikidata(cache: &Path, almanac: &Path) -> io::Result<Entries> {
    let mut entries = Entries::default();
    for line in fs::read_to_string(almanac)?.lines() {
        let c: Vec<&str> = line.split('\t').collect();
        match c[..] {
            [name, "=", id, links, shown, kind, ..] => entries.add(Entry { id: id.into(), shown: format!("{shown} ({kind}, {id})"), names: vec![name.into()], others: Vec::new(), known: links.parse().unwrap_or(0) }),
            [name, ">", id, ..] if is_qid(id) => entries.add(Entry { id: id.into(), shown: id.into(), others: vec![name.into()], ..Entry::default() }),
            _ => {}
        }
    }
    // An other name can come before its item in the file.
    let mut shown: HashMap<String, String> = HashMap::new();
    for line in fs::read_to_string(almanac)?.lines() {
        let c: Vec<&str> = line.split('\t').collect();
        if let [_, "=", id, _, label, kind, ..] = c[..] {
            shown.insert(id.into(), format!("{label} ({kind}, {id})"));
        }
    }
    let labels = read_rows(cache, LABELS_DIR)?;
    let mut named = HashSet::new();
    for lang in ["en", "mul"] {
        for r in labels.iter().filter(|r| r.len() == 4 && r[3] == lang) {
            let label = r[1] == "label" && !named.contains(&(r[0].clone(), "en"));
            if label {
                named.insert((r[0].clone(), "en"));
                shown.entry(r[0].clone()).or_insert_with(|| format!("{} ({})", r[2], r[0]));
            }
            let (names, others) = if label { (vec![key(&r[2])], Vec::new()) } else { (Vec::new(), vec![key(&r[2])]) };
            entries.add(Entry { id: r[0].clone(), names, others, ..Entry::default() });
        }
    }
    for e in &mut entries.list {
        if let Some(s) = shown.remove(&e.id) {
            e.shown = s;
        }
    }
    entries.index();
    Ok(entries)
}

/// Every word of peeso's ConceptNet image, one entry each.
pub fn words(image_names: &Path) -> io::Result<Entries> {
    let mut entries = Entries::default();
    for word in fs::read_to_string(image_names)?.lines().filter_map(|l| l.split('\t').nth(1)) {
        entries.add(Entry { id: word.into(), shown: word.into(), names: vec![key(word)], ..Entry::default() });
    }
    entries.index();
    Ok(entries)
}

/// The IT pack's things: every subject and object of its facts.
pub fn pack(facts: &Path) -> io::Result<Entries> {
    let mut entries = Entries::default();
    for line in fs::read_to_string(facts)?.lines().filter(|l| !l.starts_with('#')) {
        let c: Vec<&str> = line.split('|').map(str::trim).collect();
        for name in [c.first(), c.get(2)].into_iter().flatten().filter(|n| !n.is_empty()) {
            entries.add(Entry { id: (*name).into(), shown: (*name).into(), names: vec![key(name)], ..Entry::default() });
        }
    }
    entries.index();
    Ok(entries)
}

/// The drive facts' things: the drive models and the readings ("pending sectors").
pub fn drives(observed: &Path) -> io::Result<Entries> {
    let mut entries = Entries::default();
    for line in fs::read_to_string(observed)?.lines().filter(|l| !l.starts_with('#')) {
        let Some((model, reading)) = line.split('\t').next().and_then(|c| c.split_once(": ")) else { continue };
        for name in [model, reading.split(" (").next().unwrap_or(reading)] {
            entries.add(Entry { id: name.into(), shown: name.into(), names: vec![key(name)], ..Entry::default() });
        }
    }
    entries.index();
    Ok(entries)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wordnet_ids_lose_the_leading_digit_and_the_satellite_mark() {
        assert_eq!(wordnet31("102086723-n").as_deref(), Some("02086723-n"));
        assert_eq!(wordnet31("302193771-s").as_deref(), Some("02193771-a"));
        assert_eq!(wordnet31("x"), None);
        assert_eq!(attr("<Synset id=\"a\" ili=\"i1\">", "ili"), Some("i1"));
    }
}
