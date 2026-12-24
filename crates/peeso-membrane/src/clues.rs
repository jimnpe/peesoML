//! What each source says about an entry, as sets of words the matcher compares: other names,
//! definition, neighbours and kind. No link between the sources is read here.

use std::collections::{BTreeSet, HashMap};
use std::fs::{self, File};
use std::io::{self, BufRead, BufReader};
use std::path::Path;

use flate2::read::MultiGzDecoder;
use wikidata::sparql::LABELS_DIR;

use crate::names::{Entries, key};
use crate::near::{Near, word};
use crate::own::attr;
use crate::solar_wikidata::read_rows;

/// Words by number, sorted.
pub type Bag = Vec<u32>;

#[derive(Default)]
pub struct Vocab {
    at: HashMap<String, u32>,
    /// In how many clues each word is.
    seen: Vec<u32>,
    clues: u32,
}

const STOP: &str = " a an the of to in on at by for from with and or is are was were be been as it its that which who whose any some used having not no into than one something someone especially usually often such other etc his her their this these those can may ";

/// A plural's `s` goes, so "network cards" meets "network card".
pub fn stem(w: &str) -> String {
    match w.len() {
        5.. if w.ends_with("ies") => format!("{}y", &w[..w.len() - 3]),
        4.. if w.ends_with('s') && !w.ends_with("ss") && !w.ends_with("us") && !w.ends_with("is") => w[..w.len() - 1].into(),
        _ => w.into(),
    }
}

pub fn stop(w: &str) -> bool {
    STOP.contains(&format!(" {w} "))
}

impl Vocab {
    pub fn bag<'a>(&mut self, texts: impl IntoIterator<Item = &'a str>) -> Bag {
        let mut out = BTreeSet::new();
        for t in texts {
            for w in key(t).split(' ').filter(|w| !w.is_empty() && !stop(w)) {
                let n = self.at.len() as u32;
                out.insert(*self.at.entry(stem(w)).or_insert(n));
            }
        }
        out.into_iter().collect()
    }

    fn count(&mut self, c: &Clue) {
        self.seen.resize(self.at.len(), 0);
        self.clues += 1;
        for w in union(&[&c.definition, &c.near, &c.kind]) {
            self.seen[w as usize] += 1;
        }
    }

    /// How often words were seen, to be put back after reading entries the matcher never learned
    /// from: they may not change what a word weighs.
    pub fn counts(&self) -> (Vec<u32>, u32) {
        (self.seen.clone(), self.clues)
    }

    pub fn put_back(&mut self, counts: (Vec<u32>, u32)) {
        (self.seen, self.clues) = counts;
    }

    /// The words by number.
    pub fn words(&self) -> HashMap<u32, &str> {
        self.at.iter().map(|(w, n)| (*n, w.as_str())).collect()
    }

    /// A rare word says more than a common one.
    pub fn weight(&self, w: u32) -> f32 {
        let n = self.seen.get(w as usize).copied().unwrap_or(0);
        ((1.0 + self.clues as f32) / (1.0 + n as f32)).ln()
    }
}

pub fn union(bags: &[&Bag]) -> Bag {
    let mut all: Bag = bags.iter().flat_map(|b| b.iter().copied()).collect();
    all.sort_unstable();
    all.dedup();
    all
}

#[derive(Clone, Debug, Default)]
pub struct Clue {
    /// Names beside the entry's own, in the form names are compared in.
    pub aliases: Vec<String>,
    pub definition: Bag,
    pub near: Bag,
    pub kind: Bag,
    /// The sense a ConceptNet entry names, such as "roller coaster" for one of the black mambas.
    pub sense: Bag,
    /// Its main kind as one word or phrase: what kinds are learned to go together from.
    pub main: String,
    /// Written with a capital, where the source keeps capitals.
    pub proper: Option<bool>,
    /// Part of speech (n, v, a, r) and WordNet's own category ("animal").
    pub speech: Option<char>,
    pub category: Option<String>,
}

pub type Clues = HashMap<String, Clue>;

const KIND: [&str; 3] = ["IsA", "InstanceOf", "HasContext"];

/// ConceptNet's clues for its linked entries. Without `wordnet`, nothing that came from WordNet
/// is used: no facts of its dataset, and neither the part of speech nor the category that a
/// WordNet sense carries in its URI. All WordNet senses of a word then look the same.
pub fn conceptnet(list: &Entries, near: &HashMap<String, Vec<Near>>, wordnet: bool, v: &mut Vocab) -> Clues {
    let none = Vec::new();
    let mut out = Clues::new();
    for e in &list.list {
        let p: Vec<&str> = e.id.split('/').skip(4).collect();
        let is_wordnet = p.get(1) == Some(&"wn");
        // An entry that names a sense of its own keeps to the facts about that sense; a WordNet
        // one can't tell, without WordNet, which of the word's facts are about it.
        let exact = p.len() > 2 && !is_wordnet;
        let facts: Vec<&Near> = near.get(&word(&e.id)).unwrap_or(&none).iter().filter(|n| if n.wordnet { wordnet && n.uri == e.id } else { !exact || n.uri == e.id }).collect();
        let mut c = Clue { aliases: facts.iter().filter(|n| n.relation == "Synonym").map(|n| key(&n.other)).collect(), ..Clue::default() };
        c.aliases.sort();
        c.aliases.dedup();
        let is_kind = |n: &Near| KIND.contains(&n.relation.as_str()) && n.from;
        let mark = if is_wordnet { "" } else { p.get(2).copied().unwrap_or("") };
        c.sense = v.bag([mark.replace('_', " ").as_str()]);
        c.kind = v.bag(facts.iter().filter(|n| is_kind(n)).map(|n| n.other.as_str()).chain([mark.replace('_', " ").as_str()]));
        c.near = v.bag(facts.iter().filter(|n| !is_kind(n) && n.relation != "Antonym" && n.relation != "FormOf").map(|n| n.other.as_str()));
        if is_wordnet && wordnet {
            c.speech = p.first().and_then(|s| s.chars().next());
            c.category = p.get(2).map(|s| s.to_lowercase());
        }
        v.count(&c);
        out.insert(e.id.clone(), c);
    }
    out
}

/// The dictionary's clues: its definitions, and WordNet's relations between its meanings.
pub fn dictionary(list: &Entries, xml: &Path, v: &mut Vocab) -> io::Result<Clues> {
    let id_of = |s: &str| s.trim_start_matches("oewn-").replace("-s", "-a");
    let (mut above, mut around) = (HashMap::<String, Vec<String>>::new(), HashMap::<String, Vec<String>>::new());
    let (mut category, mut capital) = (HashMap::new(), HashMap::<String, bool>::new());
    let (mut id, mut lemma) = (String::new(), String::new());
    for line in BufReader::new(MultiGzDecoder::new(File::open(xml)?)).lines() {
        let line = line?;
        let line = line.trim_start();
        if line.starts_with("<Lemma ") {
            lemma = attr(line, "writtenForm").unwrap_or("").into();
        } else if line.starts_with("<Sense ") {
            let upper = lemma.starts_with(char::is_uppercase);
            capital.entry(id_of(attr(line, "synset").unwrap_or(""))).and_modify(|u| *u &= upper).or_insert(upper);
        } else if line.starts_with("<Synset ") {
            id = id_of(attr(line, "id").unwrap_or(""));
            category.insert(id.clone(), attr(line, "lexfile").and_then(|l| l.split('.').nth(1)).unwrap_or("").to_lowercase());
        } else if line.starts_with("<SynsetRelation ") {
            let to = id_of(attr(line, "target").unwrap_or(""));
            match attr(line, "relType").unwrap_or("") {
                "hypernym" | "instance_hypernym" => above.entry(id.clone()).or_default().push(to),
                "antonym" => {}
                _ => around.entry(id.clone()).or_default().push(to),
            }
        }
    }
    let names = |id: &str| list.get(id).map(|e| e.names.join(" ")).unwrap_or_default();
    let mut out = Clues::new();
    for e in &list.list {
        let (mut chain, mut step) = (Vec::new(), vec![e.id.clone()]);
        for _ in 0..3 {
            step = step.iter().flat_map(|s| above.get(s).into_iter().flatten().cloned()).collect();
            chain.extend(step.iter().map(|s| names(s)));
        }
        let cat = category.get(&e.id).cloned().unwrap_or_default();
        chain.push(cat.clone());
        let near: Vec<String> = around.get(&e.id).into_iter().flatten().map(|s| names(s)).collect();
        let c = Clue {
            aliases: e.names.clone(),
            definition: v.bag([e.shown.split_once(": ").map_or("", |s| s.1)]),
            near: v.bag(near.iter().map(String::as_str)),
            kind: v.bag(chain.iter().map(String::as_str)),
            proper: capital.get(&e.id).copied(),
            speech: e.id.chars().last(),
            main: cat.clone(),
            category: Some(cat),
            ..Clue::default()
        };
        v.count(&c);
        out.insert(e.id.clone(), c);
    }
    Ok(out)
}

/// Wikidata's clues: the almanac's kind and facts, and the IT import's statements. peesoML has
/// no Wikidata descriptions, so there is no definition.
pub fn wikidata(list: &Entries, cache: &Path, almanac: &Path, v: &mut Vocab) -> io::Result<Clues> {
    let mut texts: HashMap<String, (Vec<String>, Vec<String>)> = HashMap::new();
    let mut label: HashMap<String, String> = HashMap::new();
    for line in fs::read_to_string(almanac)?.lines() {
        let c: Vec<&str> = line.split('\t').collect();
        if let [_, "=", id, _, shown, kind, facts @ ..] = &c[..] {
            let t = texts.entry(id.to_string()).or_default();
            t.0.push(kind.to_string());
            t.1.extend(facts.iter().filter_map(|f| f.split('|').nth(1)).map(str::to_string));
            label.insert(id.to_string(), shown.to_string());
        }
    }
    for r in read_rows(cache, "statements-v2").unwrap_or_default().iter().filter(|r| r.len() == 6 && !r[4].is_empty()) {
        let t = texts.entry(r[0].clone()).or_default();
        if matches!(r[1].as_str(), "P31" | "P279") { t.0.push(r[4].clone()) } else { t.1.push(r[4].clone()) }
    }
    for r in read_rows(cache, LABELS_DIR)?.iter().filter(|r| r.len() == 4 && r[1] == "label") {
        label.entry(r[0].clone()).or_insert_with(|| r[2].clone());
    }
    let mut out = Clues::new();
    for e in &list.list {
        let (kind, near) = texts.remove(&e.id).unwrap_or_default();
        let c = Clue {
            main: kind.first().cloned().unwrap_or_default(),
            aliases: e.others.clone(),
            near: v.bag(near.iter().map(String::as_str)),
            kind: v.bag(kind.iter().map(String::as_str)),
            proper: label.get(&e.id).map(|l| l.starts_with(char::is_uppercase)),
            speech: Some('n'),
            ..Clue::default()
        };
        v.count(&c);
        out.insert(e.id.clone(), c);
    }
    Ok(out)
}

/// The almanac's facts by item, in words, each with its credit.
pub fn facts(almanac: &Path) -> io::Result<HashMap<String, Vec<(String, String)>>> {
    let mut out: HashMap<String, Vec<(String, String)>> = HashMap::new();
    for line in fs::read_to_string(almanac)?.lines() {
        let c: Vec<&str> = line.split('\t').collect();
        if let [_, "=", id, _, _, _, facts @ ..] = &c[..] {
            let list = facts.iter().map(|f| f.split('|').collect::<Vec<_>>()).filter(|f| f.len() > 2);
            out.entry(id.to_string()).or_default().extend(list.map(|f| (format!("{} {}", f[0], f[1]), f[2].to_string())));
        }
    }
    Ok(out)
}

/// The share of clues that have each kind of clue: other names, definition, neighbours, kind.
pub fn coverage(clues: &Clues) -> [f64; 4] {
    let n = clues.len().max(1) as f64;
    [|c: &Clue| !c.aliases.is_empty(), |c: &Clue| !c.definition.is_empty(), |c: &Clue| !c.near.is_empty(), |c: &Clue| !c.kind.is_empty()].map(|f| clues.values().filter(|c| f(c)).count() as f64 / n)
}
