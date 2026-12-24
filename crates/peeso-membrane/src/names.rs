//! One source's entries and the names they go by, for looking up who shares a name.

use std::collections::{HashMap, HashSet};

pub use almanac::key;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Entry {
    pub id: String,
    /// As the source writes it, with a word on which one is meant.
    pub shown: String,
    /// Its names, in the form names are compared in. A dictionary meaning goes by each of its
    /// words alike; a Wikidata item has one name, and the rest are other names.
    pub names: Vec<String>,
    pub others: Vec<String>,
    /// How well known it is, to choose between namesakes: more is better.
    pub known: i64,
}

#[derive(Default)]
pub struct Entries {
    pub list: Vec<Entry>,
    at: HashMap<String, usize>,
    by_name: HashMap<String, Vec<usize>>,
    by_any: HashMap<String, Vec<usize>>,
}

impl Entries {
    /// Adds an entry, or adds to the one with the same ID.
    pub fn add(&mut self, e: Entry) {
        match self.at.get(&e.id) {
            Some(&i) => {
                let old = &mut self.list[i];
                old.names.extend(e.names);
                old.others.extend(e.others);
                old.known = old.known.max(e.known);
            }
            None => {
                self.at.insert(e.id.clone(), self.list.len());
                self.list.push(e);
            }
        }
    }

    /// Call once after the last `add`.
    pub fn index(&mut self) {
        for (i, e) in self.list.iter_mut().enumerate() {
            let mut seen = HashSet::new();
            e.names.retain(|n| !n.is_empty() && seen.insert(n.clone()));
            e.others.retain(|n| !n.is_empty() && seen.insert(n.clone()));
            for n in &e.names {
                self.by_name.entry(n.clone()).or_default().push(i);
            }
            for n in e.names.iter().chain(&e.others) {
                self.by_any.entry(n.clone()).or_default().push(i);
            }
        }
    }

    pub fn get(&self, id: &str) -> Option<&Entry> {
        self.at.get(id).map(|&i| &self.list[i])
    }

    /// The entries that have this as their name, or (`any`) as any of their names.
    pub fn called(&self, name: &str, any: bool) -> impl Iterator<Item = &Entry> {
        let map = if any { &self.by_any } else { &self.by_name };
        map.get(name).into_iter().flatten().map(|&i| &self.list[i])
    }
}
