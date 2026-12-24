//! The answer key between two sources, made from links the sources themselves state, and how far
//! names alone get on it. Pairs are sorted by how hard they are, because names already solve the
//! easy ones.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use wikidata::concept_id;

use crate::names::{Entries, Entry};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Class {
    /// Same name, and nothing else on either side has it as its name.
    Easy,
    /// Same name, but something else on either side has it too.
    Shared,
    /// Different names, but one side lists the other's name as another name.
    OtherName,
    /// No name in common.
    NoName,
}

impl Class {
    pub const ALL: [Class; 4] = [Self::Easy, Self::Shared, Self::OtherName, Self::NoName];

    pub fn name(self) -> &'static str {
        match self {
            Self::Easy => "easy",
            Self::Shared => "shared name",
            Self::OtherName => "different, known as other name",
            Self::NoName => "different, no name in common",
        }
    }
}

pub fn class(a: &Entry, b: &Entry, left: &Entries, right: &Entries) -> Class {
    let same: Vec<&String> = a.names.iter().filter(|n| b.names.contains(n)).collect();
    if !same.is_empty() {
        let alone = |n: &str| left.called(n, false).count() == 1 && right.called(n, false).count() == 1;
        return if same.iter().any(|n| alone(n)) { Class::Easy } else { Class::Shared };
    }
    if share_name(a, b) { Class::OtherName } else { Class::NoName }
}

/// A name or an other name of the one is also one of the other's, letter for letter. A synonym
/// that ConceptNet states is not a name.
pub fn share_name(a: &Entry, b: &Entry) -> bool {
    a.names.iter().chain(&a.others).any(|n| b.names.contains(n) || b.others.contains(n))
}

/// What names alone would answer for `a`: the only one with the name or, failing that, the only
/// one with it as another name. With `best`, the best known of several instead of nothing.
pub fn by_name<'a>(a: &Entry, right: &'a Entries, best: bool) -> Option<&'a Entry> {
    for any in [false, true] {
        let mut found: Vec<&Entry> = a.names.iter().flat_map(|n| right.called(n, any)).collect();
        found.sort_by(|x, y| y.known.cmp(&x.known).then_with(|| x.id.cmp(&y.id)));
        found.dedup_by(|x, y| x.id == y.id);
        match found[..] {
            [] => {}
            [one] => return Some(one),
            [first, ..] => return best.then_some(first),
        }
    }
    None
}

/// Half of the left entries are for practice, the other half stays unseen until it is scored.
/// All pairs of one entry are on the same side.
pub fn practice(seed: u64, id: &str) -> bool {
    // The hash's low bit only depends on the bytes' low bits, so a high one is used.
    concept_id(&format!("{seed}/{id}")) >> 40 & 1 == 0
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Score {
    pub pairs: usize,
    pub practice: usize,
    /// Names alone: found, another one proposed instead, nothing said.
    pub strict: [usize; 3],
    /// The same when the best known namesake is taken.
    pub best: [usize; 3],
}

pub type Pairs = BTreeMap<(String, String), BTreeSet<String>>;

pub struct Key<'a> {
    pub left: &'a Entries,
    pub right: &'a Entries,
    /// (left ID, right ID) → the credits that say so. Both ends are entries.
    pub pairs: Pairs,
    /// Stated links with an end that peeso doesn't have.
    pub outside: usize,
    /// Left entries that peeso has, but none of their stated partners: "none of these" is right.
    pub none: BTreeSet<String>,
}

impl<'a> Key<'a> {
    pub fn new(left: &'a Entries, right: &'a Entries, stated: Pairs) -> Self {
        let all = stated.len();
        let mut none: BTreeSet<String> = stated.keys().filter(|k| left.get(&k.0).is_some()).map(|k| k.0.clone()).collect();
        let pairs: Pairs = stated.into_iter().filter(|((a, b), _)| left.get(a).is_some() && right.get(b).is_some()).collect();
        for (a, _) in pairs.keys() {
            none.remove(a);
        }
        Self { left, right, outside: all - pairs.len(), pairs, none }
    }

    pub fn classes(&self) -> impl Iterator<Item = (&Entry, &Entry, Class, &BTreeSet<String>)> {
        self.pairs.iter().map(|((a, b), credit)| {
            let (a, b) = (self.left.get(a).expect("kept"), self.right.get(b).expect("kept"));
            (a, b, class(a, b, self.left, self.right), credit)
        })
    }

    /// Scores names alone on the practice half only.
    pub fn score(&self, seed: u64) -> BTreeMap<Class, Score> {
        let mut out: BTreeMap<Class, Score> = BTreeMap::new();
        for (a, b, class, _) in self.classes() {
            let s = out.entry(class).or_default();
            s.pairs += 1;
            if !practice(seed, &a.id) {
                continue;
            }
            s.practice += 1;
            for (best, count) in [(false, &mut s.strict), (true, &mut s.best)] {
                let i = match by_name(a, self.right, best) {
                    Some(got) if got.id == b.id => 0,
                    // A right answer for another pair of the same entry isn't wrong.
                    Some(got) if !self.pairs.contains_key(&(a.id.clone(), got.id.clone())) => 1,
                    _ => 2,
                };
                count[i] += 1;
            }
        }
        out
    }

    /// Each left entry once: its stated partners here, and the easiest class among them.
    pub fn entries(&self) -> BTreeMap<&str, (Class, BTreeSet<&str>)> {
        let mut out: BTreeMap<&str, (Class, BTreeSet<&str>)> = BTreeMap::new();
        for (a, b, class, _) in self.classes() {
            let e = out.entry(&a.id).or_insert((class, BTreeSet::new()));
            e.0 = e.0.min(class);
            e.1.insert(&b.id);
        }
        out
    }

    /// Left entries linked to several right ones, and the other way round.
    pub fn several(&self) -> (usize, usize) {
        let (mut l, mut r): (HashMap<&str, usize>, HashMap<&str, usize>) = Default::default();
        for (a, b) in self.pairs.keys() {
            *l.entry(a).or_default() += 1;
            *r.entry(b).or_default() += 1;
        }
        let many = |m: HashMap<&str, usize>| m.values().filter(|n| **n > 1).count();
        (many(l), many(r))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entries(list: &[(&str, &[&str], &[&str], i64)]) -> Entries {
        let own = |n: &[&str]| n.iter().map(|s| s.to_string()).collect();
        let mut e = Entries::default();
        for (id, names, others, known) in list {
            e.add(Entry { id: id.to_string(), shown: id.to_string(), names: own(names), others: own(others), known: *known });
        }
        e.index();
        e
    }

    #[test]
    fn pairs_are_sorted_by_how_hard_they_are() {
        let l = entries(&[("router", &["router"], &[], 0), ("mouse", &["mouse"], &[], 0), ("nic", &["network card"], &[], 0), ("psu", &["power brick"], &[], 0)]);
        let r = entries(&[("Q1", &["router"], &[], 9), ("Q2", &["mouse"], &[], 5), ("Q3", &["mouse"], &[], 80), ("Q4", &["network interface controller"], &["network card"], 9), ("Q5", &["power supply"], &[], 9)]);
        let stated: Pairs = [("router", "Q1"), ("mouse", "Q2"), ("nic", "Q4"), ("psu", "Q5"), ("psu", "Q99")].iter().map(|(a, b)| ((a.to_string(), b.to_string()), BTreeSet::new())).collect();
        let k = Key::new(&l, &r, stated);
        assert_eq!((k.pairs.len(), k.outside), (4, 1));
        assert_eq!(k.entries()["psu"], (Class::NoName, BTreeSet::from(["Q5"])));
        let got: Vec<Class> = k.classes().map(|c| c.2).collect();
        assert_eq!(got, vec![Class::Shared, Class::OtherName, Class::NoName, Class::Easy]);
        let mouse = l.get("mouse").unwrap();
        assert_eq!(by_name(mouse, &r, false), None, "two have the name");
        assert_eq!(by_name(mouse, &r, true).unwrap().id, "Q3", "the best known one, wrong here");
        assert_eq!(by_name(l.get("nic").unwrap(), &r, false).unwrap().id, "Q4");
        let half = (0..1000).filter(|i| practice(7, &format!("Q{i}"))).count();
        assert!((430..570).contains(&half), "{half}");
    }
}
