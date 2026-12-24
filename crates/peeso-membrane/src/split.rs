//! Which linked entries train the matcher, which are for choosing (dev), and which stay unseen
//! until the one final score. Everything joined by a link, directly or through a third source,
//! falls on the same side, and so do all senses of a word.

use std::collections::{BTreeMap, HashMap, HashSet};

use wikidata::concept_id;

use crate::links::{Pairs, practice};
use crate::names::Entries;
use crate::near::word;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Part {
    Train,
    Dev,
    HeldOut,
    /// Looked at before and of no more use (only in the second look with the halves changed over).
    Seen,
}

#[derive(Default)]
pub struct Groups {
    at: HashMap<String, usize>,
    up: Vec<usize>,
}

impl Groups {
    fn node(&mut self, id: &str) -> usize {
        if let Some(&i) = self.at.get(id) {
            return i;
        }
        self.up.push(self.up.len());
        self.at.insert(id.into(), self.up.len() - 1);
        self.up.len() - 1
    }

    fn root(&self, mut i: usize) -> usize {
        while self.up[i] != i {
            i = self.up[i];
        }
        i
    }

    pub fn join(&mut self, a: &str, b: &str) {
        let (a, b) = (self.node(a), self.node(b));
        let (a, b) = (self.root(a), self.root(b));
        // The smaller number wins, so the order of the links alone decides the name of a group.
        let (low, high) = (a.min(b), a.max(b));
        self.up[high] = low;
    }

    /// Links between `left` entries and anything, also with an end peesoML doesn't have.
    pub fn add(&mut self, left: &Entries, stated: &Pairs) {
        for (a, b) in stated.keys() {
            self.join(a, b);
            // All senses of a word, and an item with that word as its name.
            if a.starts_with("/c/") {
                self.join(a, &format!("name:{}", crate::names::key(&word(a))));
            } else if let Some(e) = left.get(a) {
                for n in &e.names {
                    self.join(a, &format!("name:{n}"));
                }
            }
        }
    }

    /// The part of every known ID. A group's name is its smallest member, so it doesn't depend on
    /// the order of anything.
    pub fn parts(&self, seed: u64) -> HashMap<String, Part> {
        let mut first: HashMap<usize, &str> = HashMap::new();
        for (id, &i) in &self.at {
            let e = first.entry(self.root(i)).or_insert(id);
            *e = (*e).min(id);
        }
        self.at.iter().map(|(id, &i)| (id.clone(), part(seed, first[&self.root(i)]))).collect()
    }

    /// Number of groups, and the IDs in the biggest.
    pub fn sizes(&self) -> (usize, usize) {
        let mut n: HashMap<usize, usize> = HashMap::new();
        for &i in self.at.values() {
            *n.entry(self.root(i)).or_default() += 1;
        }
        (n.len(), n.values().copied().max().unwrap_or(0))
    }
}

/// The halves changed over: the matcher learns from the half that was held out, and what the first
/// one learned from, which no matcher was ever scored on, is scored. The old dev part was seen.
pub fn changed_over(parts: &HashMap<String, Part>, seed: u64) -> HashMap<String, Part> {
    let other = |id: &str, p: Part| match p {
        Part::Train => Part::HeldOut,
        Part::HeldOut if concept_id(&format!("over/{seed}/{id}")) >> 24 & 0xffff < 13107 => Part::Dev,
        Part::HeldOut => Part::Train,
        Part::Dev | Part::Seen => Part::Seen,
    };
    parts.iter().map(|(id, p)| (id.clone(), other(id, *p))).collect()
}

/// Half held out; of the rest, a fifth for choosing.
fn part(seed: u64, id: &str) -> Part {
    if !practice(seed, id) {
        return Part::HeldOut;
    }
    if concept_id(&format!("dev/{seed}/{id}")) >> 24 & 0xffff < 13107 { Part::Dev } else { Part::Train }
}

/// Leaks of the old split, which was made by left entry.
#[derive(Debug, Default, PartialEq)]
pub struct Leaks {
    /// Words with senses in both halves, right entries in both halves, practice pairs that share
    /// a word or a right end with a held-out pair.
    pub words: usize,
    pub right: usize,
    pub same_key: usize,
    /// Practice pairs joined to a held-out pair of any key, however long the way.
    pub any_way: usize,
    pub practice: usize,
}

/// One result per key, in the order given.
pub fn leaks(keys: &[&Pairs], seed: u64) -> Vec<Leaks> {
    let name = |a: &str| if a.starts_with("/c/") { format!("word:{}", word(a)) } else { a.to_string() };
    let mut groups = Groups::default();
    for p in keys {
        for (a, b) in p.keys() {
            groups.join(&name(a), b);
        }
    }
    let group = |id: &str| groups.root(groups.at[id]);
    let held: HashSet<usize> = keys.iter().flat_map(|p| p.keys()).filter(|k| !practice(seed, &k.0)).map(|k| group(&k.1)).collect();
    keys.iter()
        .map(|p| {
            let mut ends: [BTreeMap<String, [bool; 2]>; 2] = Default::default();
            for (a, b) in p.keys() {
                let half = usize::from(practice(seed, a));
                ends[0].entry(name(a)).or_default()[half] = true;
                ends[1].entry(b.clone()).or_default()[half] = true;
            }
            let both = |i: usize, id: &str| ends[i].get(id).is_some_and(|h| h[0] && h[1]);
            let mut l = Leaks { words: ends[0].values().filter(|h| h[0] && h[1]).count(), right: ends[1].values().filter(|h| h[0] && h[1]).count(), ..Leaks::default() };
            for (a, b) in p.keys().filter(|k| practice(seed, &k.0)) {
                l.practice += 1;
                l.same_key += usize::from(both(0, &name(a)) || both(1, b));
                l.any_way += usize::from(held.contains(&group(b)));
            }
            l
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pairs(list: &[(&str, &str)]) -> Pairs {
        list.iter().map(|(a, b)| ((a.to_string(), b.to_string()), Default::default())).collect()
    }

    #[test]
    fn everything_joined_stays_on_one_side() {
        let none = Entries::default();
        let mut long = Vec::new();
        for i in 0..400 {
            long.push((format!("/c/en/w{i}/n/wn/animal"), format!("{i}-n")));
            long.push((format!("/c/en/w{i}/n/wn/food"), format!("{i}-v")));
        }
        let first: Pairs = long.iter().map(|p| (p.clone(), Default::default())).collect();
        // An item joins the words 0 and 1 through a third source.
        let (second, third) = (pairs(&[("/c/en/w1", "Q1")]), pairs(&[("Q1", "0-n")]));
        for seed in 0..20 {
            let mut g = Groups::default();
            for p in [&first, &second, &third] {
                g.add(&none, p);
            }
            let part = g.parts(seed);
            for i in 0..400 {
                assert_eq!(part[&format!("{i}-n")], part[&format!("{i}-v")]);
            }
            assert_eq!(part["0-n"], part["1-v"]);
            let held = part.values().filter(|p| **p == Part::HeldOut).count();
            assert!((part.len() * 2 / 5..part.len() * 3 / 5).contains(&held));
        }
        let old = leaks(&[&first, &second, &third], 7);
        assert!(old[0].words > 100 && old[0].words <= old[0].any_way && old[0].same_key <= old[0].any_way, "{old:?}");
    }
}
