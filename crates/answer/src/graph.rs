//! Read-only view of a base-graph image for answering: concept names, typed edges and the
//! dataset credit. Only the name table and an id index are loaded; edges are read from the
//! memory-mapped image on demand, and hypervectors are never touched, so answering stays far
//! below the image's size in memory.

use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use storage_mmap::{HdcMmap, Relation};
use wonder::encode::lemma::lemma_candidates;

/// ConceptNet weight units per Q15 step (the compiler stores `weight * 3276.8`).
const Q15_PER_WEIGHT: f32 = 3_276.8;

/// One stored fact `from --relation--> to` with its edge weight (ConceptNet units, ≤ 10).
#[derive(Clone, Debug, PartialEq)]
pub struct Fact {
    pub from: u64,
    pub relation: Relation,
    pub to: u64,
    pub weight: f32,
    pub source: String,
}

pub struct Graph {
    mmap: HdcMmap,
    by_name: HashMap<String, u64>,
    names: HashMap<u64, String>,
    /// (concept id, node index), sorted by id.
    index: Vec<(u64, u32)>,
    pub source: String,
}

/// `dataset (license)` from `<image>.source`, or "unknown dataset", never a guess.
pub fn load_source(image: &Path) -> String {
    let text = fs::read_to_string(format!("{}.source", image.display())).unwrap_or_default();
    let field = |k: &str| text.lines().find_map(|l| l.split_once('=').filter(|(a, _)| a.trim() == k).map(|(_, b)| b.trim().to_string()));
    match (field("dataset"), field("license")) {
        (Some(d), Some(l)) => format!("{d} ({l})"),
        (Some(d), None) => d,
        _ => "unknown dataset".to_string(),
    }
}

impl Graph {
    /// Opens `image` and its `<image>.names` sidecar (required: names must be exact).
    pub fn open(image: &Path) -> io::Result<Self> {
        let mmap = HdcMmap::open(image)?;
        let names_path = PathBuf::from(format!("{}.names", image.display()));
        let text = fs::read_to_string(&names_path)
            .map_err(|e| io::Error::new(e.kind(), format!("{}: {e} (rebuild the image to get it)", names_path.display())))?;
        let (mut by_name, mut names) = (HashMap::new(), HashMap::new());
        for line in text.lines() {
            if let Some((id, name)) = line.split_once('\t')
                && let Ok(id) = id.parse::<u64>()
            {
                by_name.entry(name.to_string()).or_insert(id);
                names.entry(id).or_insert_with(|| name.to_string());
            }
        }
        let mut index: Vec<(u64, u32)> = mmap.metas().iter().enumerate().map(|(i, m)| (m.concept_id, i as u32)).collect();
        index.sort_unstable();
        Ok(Self { mmap, by_name, names, index, source: load_source(image) })
    }

    pub fn name(&self, id: u64) -> String {
        self.names.get(&id).cloned().unwrap_or_else(|| "something unnamed".to_string())
    }

    fn node(&self, id: u64) -> Option<usize> {
        self.index.binary_search_by_key(&id, |x| x.0).ok().map(|i| self.index[i].1 as usize)
    }

    /// Number of edges of a concept: how established it is (ties in ranking go to it).
    pub fn degree(&self, id: u64) -> u16 {
        self.node(id).map_or(0, |i| self.mmap.metas()[i].edge_len)
    }

    /// The concept a phrase names: the phrase itself, then dictionary forms of its last word
    /// ("cats" → "cat"). Exact names only; nothing is guessed.
    pub fn resolve(&self, phrase: &str) -> Option<u64> {
        let phrase = phrase.trim();
        if phrase.is_empty() {
            return None;
        }
        if let Some(&id) = self.by_name.get(phrase) {
            return Some(id);
        }
        let (head, last) = phrase.rsplit_once(' ').map_or(("", phrase), |(h, l)| (h, l));
        lemma_candidates(last).into_iter().find_map(|l| {
            let p = if head.is_empty() { l } else { format!("{head} {l}") };
            self.by_name.get(&p).copied()
        })
    }

    fn fact(&self, from: u64, relation: Relation, to: u64, weight_q15: i16) -> Fact {
        Fact { from, relation, to, weight: f32::from(weight_q15).abs() / Q15_PER_WEIGHT, source: self.source.clone() }
    }

    /// `id`'s outgoing facts of `relation`, strongest first (ties: better-connected target).
    pub fn outgoing(&self, id: u64, relation: Relation) -> Vec<Fact> {
        let Some(i) = self.node(id) else { return Vec::new() };
        let metas = self.mmap.metas();
        let facts = self
            .mmap
            .edges_for_node(i)
            .iter()
            .filter(|e| e.relation() == relation)
            .filter_map(|e| Some(self.fact(id, relation, metas.get(e.target_idx as usize)?.concept_id, e.weight_q15)))
            .collect();
        self.ranked(facts, |f| f.to)
    }

    /// Facts `x --relation--> id` (a scan of the edge table; no vectors are read).
    pub fn incoming(&self, id: u64, relation: Relation) -> Vec<Fact> {
        let Some(target) = self.node(id) else { return Vec::new() };
        let mut facts = Vec::new();
        for (from_idx, meta) in self.mmap.metas().iter().enumerate() {
            for e in self.mmap.edges_for_node(from_idx) {
                if e.target_idx as usize == target && e.relation() == relation {
                    facts.push(self.fact(meta.concept_id, relation, id, e.weight_q15));
                }
            }
        }
        self.ranked(facts, |f| f.from)
    }

    fn ranked(&self, mut facts: Vec<Fact>, other: impl Fn(&Fact) -> u64) -> Vec<Fact> {
        facts.sort_by(|a, b| {
            b.weight
                .total_cmp(&a.weight)
                .then(self.degree(other(b)).cmp(&self.degree(other(a))))
                .then(other(a).cmp(&other(b)))
        });
        let mut seen = std::collections::HashSet::new();
        facts.retain(|f| seen.insert(other(f)));
        facts
    }
}
