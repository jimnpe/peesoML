//! Facts that contradict each other, and which of them has the stronger evidence.
//!
//! `peeso-cli conflicts` finds them once (`detect`) and writes `<image>.conflicts`, a reviewable
//! list: both facts, the evidence for each, and the verdict. Answering only looks facts up in it.
//! Only the same subject with opposite claims counts, under any name a curated source gives it.
//! The evidence is weighed in one order for every conflict: a curated source over crowd-sourced
//! ones, then more independent sources, then the higher weight. A lead too small to count is a
//! split, and then peesoML says that its sources disagree.

mod detect;
mod opposite;
mod say;

use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};

pub use detect::{NEGATIVE, Negatives, detect};

use crate::fact::Fact;

/// Names of curated sources, as credits write them.
const CURATED: &str = include_str!("../../../data/curated_sources.txt");
/// The lead that settles a conflict, chosen on dev conflicts (DECISIONS.md): this many more
/// sources, or this much more weight. WordNet's facts all weigh 2 and OpenCyc's 1, so a smaller lead in
/// weight only says which dataset a fact came from.
pub const LEAD_SOURCES: u32 = 1;
pub const LEAD_WEIGHT: f32 = 2.0;

/// How two facts contradict each other.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    /// Two properties that are opposites ("hot", "cold").
    Opposite,
    /// A fact and its negative ("can fly", "can't fly").
    Negative,
    /// The same two words as synonyms and as opposites.
    SynonymAntonym,
}

pub const KINDS: [(Kind, &str); 3] = [(Kind::Opposite, "opposite"), (Kind::Negative, "negative"), (Kind::SynonymAntonym, "synonym-antonym")];

impl Kind {
    /// The two facts can't both be true, so the weaker one is kept out of answers. Of the others
    /// both often are true (DECISIONS.md, 2026-12-23): opposite properties ("rice can be black",
    /// "rice can be white") and words that are near synonyms and opposites are said with the
    /// other side.
    pub fn exclusive(self) -> bool {
        self == Kind::Negative
    }

    pub fn name(self) -> &'static str {
        KINDS.iter().find(|k| k.0 == self).map_or("", |k| k.1)
    }
}

/// One side of a conflict: the fact and its evidence. A negative fact keeps ConceptNet's name
/// for its relation ("NotHasProperty"), so the relation is text here.
#[derive(Clone, Debug, PartialEq)]
pub struct Side {
    pub from: String,
    pub relation: String,
    pub to: String,
    pub sources: u32,
    pub weight: f32,
    pub credits: String,
}

impl Side {
    pub fn of(f: &Fact) -> Self {
        Self { from: f.from.clone(), relation: f.relation.name().to_string(), to: f.to.clone(), sources: f.sources, weight: f.weight, credits: f.credits.join("; ") }
    }

    pub fn curated(&self) -> bool {
        CURATED.lines().filter(|l| !l.starts_with('#') && !l.trim().is_empty()).any(|n| self.credits.contains(n.trim()))
    }

    fn row(&self) -> String {
        format!("{}\t{}\t{}\t{}\t{:.2}\t{}", self.from, self.relation, self.to, self.sources, self.weight, self.credits)
    }

    fn parse(c: &[&str]) -> Option<Self> {
        Some(Self { from: c[0].into(), relation: c[1].into(), to: c[2].into(), sources: c[3].parse().ok()?, weight: c[4].parse().ok()?, credits: c[5].into() })
    }
}

/// Whether `a` beats `b` (`Some(true)`), loses to it, or neither (`None`: split).
pub fn weigh(a: &Side, b: &Side) -> Option<bool> {
    if a.curated() != b.curated() {
        return Some(a.curated());
    }
    if a.sources.abs_diff(b.sources) >= LEAD_SOURCES {
        return Some(a.sources > b.sources);
    }
    ((a.weight - b.weight).abs() >= LEAD_WEIGHT).then_some(a.weight > b.weight)
}

#[derive(Clone, Debug, PartialEq)]
pub struct Conflict {
    pub kind: Kind,
    /// The stronger fact first, unless `split`.
    pub first: Side,
    pub second: Side,
    pub split: bool,
}

impl Conflict {
    pub fn new(kind: Kind, a: Side, b: Side) -> Self {
        let won = weigh(&a, &b);
        Self::settled(kind, a, b, won)
    }

    /// A conflict something other than the evidence for each fact has settled.
    fn settled(kind: Kind, a: Side, b: Side, won: Option<bool>) -> Self {
        match won {
            Some(false) => Self { kind, first: b, second: a, split: false },
            won => Self { kind, first: a, second: b, split: won.is_none() },
        }
    }

    pub fn row(&self) -> String {
        format!("{}\t{}\t{}\t{}", if self.split { "split" } else { "first" }, self.kind.name(), self.first.row(), self.second.row())
    }
}

type Key = (String, String, String);

fn key(from: &str, relation: &str, to: &str) -> Key {
    // "shouldn’t" is "shouldn't".
    let (a, b) = (from.to_lowercase().replace('’', "'"), to.to_lowercase().replace('’', "'"));
    // Synonyms and opposites hold in both directions, so either way round is the same fact.
    let swap = matches!(relation, "Synonym" | "Antonym" | "DistinctFrom") && b < a;
    if swap { (b, relation.into(), a) } else { (a, relation.into(), b) }
}

/// The conflicts of the images in use, by fact.
#[derive(Default)]
pub struct Conflicts {
    pub all: Vec<Conflict>,
    at: HashMap<Key, Vec<usize>>,
}

/// `conceptnet.hdc` → `conceptnet.hdc.conflicts`.
pub fn path_of(image: &Path) -> PathBuf {
    PathBuf::from(format!("{}.conflicts", image.display()))
}

pub const HEADER: &str = "# Facts that contradict each other (peeso-cli conflicts): verdict (first = the first fact has the stronger evidence, split = neither), kind, then for each fact: from, relation, to, sources, weight, credits.";

impl Conflicts {
    pub fn new(all: Vec<Conflict>) -> Self {
        let mut at: HashMap<Key, Vec<usize>> = HashMap::new();
        for (i, c) in all.iter().enumerate() {
            for s in [&c.first, &c.second] {
                at.entry(key(&s.from, &s.relation, &s.to)).or_default().push(i);
            }
        }
        Self { all, at }
    }

    /// The list beside an image; none is no conflict, a broken line is an error.
    pub fn open(path: &Path) -> io::Result<Self> {
        let text = match std::fs::read_to_string(path) {
            Ok(t) => t,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(e) => return Err(e),
        };
        let parse = |l: &str| {
            let c: Vec<&str> = l.split('\t').collect();
            let kind = KINDS.iter().find(|k| c.get(1) == Some(&k.1))?.0;
            if c.len() != 14 {
                return None;
            }
            Some(Conflict { kind, first: Side::parse(&c[2..8])?, second: Side::parse(&c[8..14])?, split: c[0] == "split" })
        };
        let rows = text.lines().filter(|l| !l.starts_with('#') && !l.is_empty());
        rows.map(|l| parse(l).ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, format!("{}: not a conflict: {l}", path.display()))))
            .collect::<io::Result<Vec<_>>>()
            .map(Self::new)
    }

    fn of(&self, f: &Fact) -> impl Iterator<Item = &Conflict> {
        let hits = if self.all.is_empty() { None } else { self.at.get(&key(&f.from, f.relation.name(), &f.to)) };
        hits.into_iter().flatten().map(|&i| &self.all[i])
    }

    fn is_first(c: &Conflict, f: &Fact) -> bool {
        key(&c.first.from, &c.first.relation, &c.first.to) == key(&f.from, f.relation.name(), &f.to)
    }

    /// The fact with stronger evidence that rules `f` out, if one does.
    pub fn beaten_by(&self, f: &Fact) -> Option<&Side> {
        self.of(f).find(|c| c.kind.exclusive() && !c.split && !Self::is_first(c, f)).map(|c| &c.first)
    }

    /// The fact of this kind of conflict that stands against `f` with evidence at least as good,
    /// and whether it is better. A fact with weaker evidence isn't worth a word.
    fn against(&self, f: &Fact, kind: Kind) -> Option<(&Side, bool)> {
        let hits = self.of(f).filter(|c| c.kind == kind && (c.split || !Self::is_first(c, f)));
        hits.map(|c| (if Self::is_first(c, f) { &c.second } else { &c.first }, !c.split)).max_by_key(|h| h.1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn side(to: &str, sources: u32, weight: f32, credits: &str) -> Side {
        Side { from: "zorb".into(), relation: "HasProperty".into(), to: to.into(), sources, weight, credits: credits.into() }
    }

    #[test]
    fn curated_then_sources_then_weight() {
        let crowd = "ConceptNet 5.7 (Verbosity; CC BY 4.0)";
        let curated = "ConceptNet 5.7 (WordNet; CC BY 4.0)";
        assert_eq!(weigh(&side("a", 3, 1.0, crowd), &side("b", 1, 1.0, curated)), Some(false), "a curated source comes first");
        assert_eq!(weigh(&side("a", 3, 1.0, crowd), &side("b", 1, 9.0, crowd)), Some(true), "then more sources");
        assert_eq!(weigh(&side("a", 1, 4.0, crowd), &side("b", 1, 1.0, crowd)), Some(true), "then the weight");
        assert_eq!(weigh(&side("a", 1, 1.0, crowd), &side("b", 1, 1.0, crowd)), None);
    }

    #[test]
    fn a_list_survives_writing_and_reading() {
        let c = Conflict::new(Kind::Opposite, side("a", 1, 1.0, "x"), side("b", 3, 2.0, "y"));
        assert_eq!(c.first.to, "b", "the stronger one comes first");
        assert_eq!(key("wug", "IsA", "zorbn’t"), key("wug", "IsA", "zorbn't"), "either apostrophe");
        let path = std::env::temp_dir().join(format!("peeso_conflicts_{}", std::process::id()));
        std::fs::write(&path, format!("{HEADER}\n{}\n", c.row())).unwrap();
        assert_eq!(Conflicts::open(&path).unwrap().all, [c]);
        std::fs::write(&path, "nonsense\n").unwrap();
        assert!(Conflicts::open(&path).is_err());
        std::fs::remove_file(&path).unwrap();
        assert!(Conflicts::open(&path).unwrap().all.is_empty());
    }
}
