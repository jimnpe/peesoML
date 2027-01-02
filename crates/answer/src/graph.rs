//! Read-only view of a base-graph image for answering: concept names, typed edges, per-edge
//! provenance (agreeing sources, dataset and licence) and the image's dataset credit. The name
//! table and its sorted index are memory-mapped and binary-searched (see `names`); edges are
//! read from the memory-mapped image on demand, and hypervectors are never touched, so
//! answering stays far below the image's size in memory.

use std::collections::HashMap;
use fs_err as fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::roles::Roles;
use storage_mmap::{HdcMmap, Relation};
use wonder::encode::lemma::lemma_candidates;

use crate::fact::Fact;
use crate::names::NameTable;
use crate::provenance::Provenance;
use crate::senses::SenseRanks;

/// ConceptNet weight units per Q15 step (the compiler stores `weight * 3276.8`).
const Q15_PER_WEIGHT: f32 = 3_276.8;

pub struct Graph {
    mmap: HdcMmap,
    /// Names, original-case labels (third column) and the id → node index, all mapped.
    names: NameTable,
    pub source: String,
    /// The image's dataset name alone (for per-fact credit).
    dataset: String,
    provenance: Provenance,
    ranks: SenseRanks,
    /// Per-edge credit lines from `<image>.edgecredits` (Wikidata: item and statement IDs).
    edge_credits: Vec<String>,
    /// English Wikipedia titles of Wikidata items (`<image>.sitelinks`: id, QID, title).
    sitelinks: HashMap<u64, String>,
    /// From the image's own `.roles` file, else `data/sources.tsv`; none when neither names it.
    pub roles: Option<Roles>,
}

/// `(dataset, license)` fields of `<image>.source`.
pub fn source_fields(image: &Path) -> (Option<String>, Option<String>) {
    let text = fs::read_to_string(format!("{}.source", image.display())).unwrap_or_default();
    let field = |k: &str| text.lines().find_map(|l| l.split_once('=').filter(|(a, _)| a.trim() == k).map(|(_, b)| b.trim().to_string()));
    (field("dataset"), field("license"))
}

/// `dataset (license)` from `<image>.source`, or "unknown dataset", never a guess.
pub fn load_source(image: &Path) -> String {
    match source_fields(image) {
        (Some(d), Some(l)) if l == "unknown" => format!("{d} (licence unknown)"),
        (Some(d), Some(l)) => format!("{d} ({l})"),
        (Some(d), None) => d,
        _ => "unknown dataset".to_string(),
    }
}

/// `<image>.edgecredits`: one credit line per edge, in edge order (empty when absent).
fn load_edge_credits(image: &Path) -> io::Result<Vec<String>> {
    match fs::read_to_string(format!("{}.edgecredits", image.display())) {
        Ok(t) => Ok(t.lines().map(str::to_string).collect()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(e),
    }
}

fn load_sitelinks(image: &Path) -> io::Result<HashMap<u64, String>> {
    match fs::read_to_string(format!("{}.sitelinks", image.display())) {
        Ok(t) => Ok(t.lines().filter_map(|l| {
            let mut c = l.split('\t');
            Some((c.next()?.parse().ok()?, c.nth(1)?.to_string()))
        }).collect()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(HashMap::new()),
        Err(e) => Err(e),
    }
}

impl Graph {
    /// The English Wikipedia title of a Wikidata item's node, when it has a sitelink.
    pub fn sitelink(&self, id: u64) -> Option<&str> {
        self.sitelinks.get(&id).map(String::as_str)
    }

    /// Opens `image` and its `<image>.names` sidecar (required: names must be exact).
    pub fn open(image: &Path) -> io::Result<Self> {
        let mmap = HdcMmap::open(image)?;
        let names_path = PathBuf::from(format!("{}.names", image.display()));
        let names = NameTable::open(&names_path, &mmap)
            .map_err(|e| io::Error::new(e.kind(), format!("{}: {e} (rebuild the image to get it)", names_path.display())))?;
        let dataset = source_fields(image).0.unwrap_or_else(|| "unknown dataset".to_string());
        let roles = fs::read_to_string(format!("{}.roles", image.display())).ok().and_then(|t| Roles::parse(t.trim())).or_else(|| crate::credits::roles(&dataset));
        Ok(Self { roles, mmap, names, source: load_source(image), dataset, provenance: Provenance::open(image)?, ranks: SenseRanks::open(image)?, edge_credits: load_edge_credits(image)?, sitelinks: load_sitelinks(image)? })
    }

    pub fn name(&self, id: u64) -> String {
        self.names.name(id).unwrap_or_else(|| "something unnamed".to_string())
    }

    fn node(&self, id: u64) -> Option<usize> {
        self.names.node(id)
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
        if let Some(id) = self.names.first(phrase) {
            return Some(id);
        }
        let (head, last) = phrase.rsplit_once(' ').map_or(("", phrase), |(h, l)| (h, l));
        lemma_candidates(last).into_iter().find_map(|l| {
            let p = if head.is_empty() { l } else { format!("{head} {l}") };
            self.names.first(&p)
        })
    }

    /// The concept with exactly this name.
    pub fn resolve_exact(&self, name: &str) -> Option<u64> {
        self.names.first(name)
    }

    /// Every concept a phrase names (the one [`Graph::resolve`] finds and any others with the
    /// same name).
    pub fn resolve_all(&self, phrase: &str) -> Vec<u64> {
        let Some(id) = self.resolve(phrase) else { return Vec::new() };
        let mut ids = vec![id];
        ids.extend(self.names.ids(&self.name(id)).into_iter().skip(1));
        ids
    }

    /// The concept's label as its source writes it ("HAMMER"), when the image records one.
    pub fn label(&self, id: u64) -> Option<&str> {
        self.names.label(id)
    }

    /// The image's dataset name ("ConceptNet 5.7", "Wikidata").
    pub fn dataset(&self) -> &str {
        &self.dataset
    }

    /// The item ID at the start of the concept's first edge credit ("Q5318"), when there is one.
    pub fn first_credit_id(&self, id: u64) -> Option<String> {
        let i = self.node(id)?;
        let line = self.edge_credits.get(self.mmap.metas()[i].edge_start as usize)?;
        let q: String = line.chars().take_while(|c| c.is_ascii_alphanumeric()).collect();
        (q.len() > 1 && q.starts_with('Q')).then_some(q)
    }

    /// Is the word an ordinary dictionary word here (WordNet tags some of its facts)?
    pub fn in_wordnet(&self, id: u64) -> bool {
        self.has_senses() && self.sense_counts(id).iter().any(|&c| c > 0)
    }

    /// Does this image tag facts with WordNet senses (ConceptNet)?
    pub fn has_senses(&self) -> bool {
        !self.provenance.senses.is_empty()
    }

    /// Outgoing edges of `id` that carry no WordNet sense.
    pub fn untagged_count(&self, id: u64) -> u32 {
        let Some(i) = self.node(id) else { return 0 };
        let start = u64::from(self.mmap.metas()[i].edge_start);
        (0..self.mmap.edges_for_node(i).len() as u64).filter(|j| self.provenance.get(start + j).is_some_and(|e| e.start_senses == 0)).count() as u32
    }

    fn fact(&self, from: u64, relation: Relation, to: u64, weight_q15: i16, edge: u64, incoming: bool) -> Fact {
        let (sources, credit, sense) = match self.provenance.get(edge) {
            Some(info) => (
                u32::from(info.sources.max(1)),
                self.provenance.credit(&self.dataset, &info),
                if incoming { info.end_senses } else { info.start_senses },
            ),
            None => match self.edge_credits.get(edge as usize) {
                Some(line) => (1, format!("{} [{line}]", self.source), 0),
                None => (1, self.source.clone(), 0),
            },
        };
        let role = self.roles.as_ref().map_or_else(Default::default, |r| r.of(&credit, relation));
        Fact {
            role,
            from: self.name(from),
            relation,
            to: self.name(to),
            incoming,
            weight: f32::from(weight_q15).abs() / Q15_PER_WEIGHT,
            sources,
            credits: vec![credit],
            text: None,
            matched: 1.0,
            sense,
            ids: (from, to),
        }
    }

    /// Whether WordNet's order of senses lies beside the image.
    pub fn has_ranks(&self) -> bool {
        !self.ranks.is_empty()
    }

    /// WordNet's sense number for sense bit `bit` of concept `id`, if `<image>.senseranks` has it.
    pub fn sense_rank(&self, id: u64, bit: usize) -> Option<u32> {
        self.ranks.rank(&self.names.name(id)?, self.sense_names().get(bit)?)
    }

    /// The image's WordNet sense tags, by bit (`n/wn/animal`).
    pub fn sense_names(&self) -> &[String] {
        &self.provenance.senses
    }

    /// Facts per sense over all of `id`'s outgoing edges (any relation): bit → count.
    pub fn sense_counts(&self, id: u64) -> [u32; 64] {
        let mut counts = [0u32; 64];
        let Some(i) = self.node(id) else { return counts };
        let start = u64::from(self.mmap.metas()[i].edge_start);
        for j in 0..self.mmap.edges_for_node(i).len() {
            if let Some(info) = self.provenance.get(start + j as u64) {
                for (b, c) in counts.iter_mut().enumerate() {
                    *c += u32::from(info.start_senses & (1 << b) != 0);
                }
            }
        }
        counts
    }

    /// Every concept id in the image, in node order (for whole-image scans).
    pub fn ids(&self) -> Vec<u64> {
        self.mmap.metas().iter().map(|m| m.concept_id).collect()
    }

    /// `id`'s outgoing facts of the given relations.
    pub fn outgoing(&self, id: u64, relations: &[Relation]) -> Vec<Fact> {
        let Some(i) = self.node(id) else { return Vec::new() };
        let metas = self.mmap.metas();
        let start = u64::from(metas[i].edge_start);
        self.mmap
            .edges_for_node(i)
            .iter()
            .enumerate()
            .filter(|(_, e)| relations.contains(&e.relation()))
            .filter_map(|(j, e)| Some(self.fact(id, e.relation(), metas.get(e.target_idx as usize)?.concept_id, e.weight_q15, start + j as u64, false)))
            .collect()
    }

    /// Facts `x --relation--> id` for the given relations (one scan of the edge table; no
    /// vectors are read).
    pub fn incoming(&self, id: u64, relations: &[Relation]) -> Vec<Fact> {
        let Some(target) = self.node(id) else { return Vec::new() };
        let mut facts = Vec::new();
        for (from_idx, meta) in self.mmap.metas().iter().enumerate() {
            for (j, e) in self.mmap.edges_for_node(from_idx).iter().enumerate() {
                if e.target_idx as usize == target && relations.contains(&e.relation()) {
                    facts.push(self.fact(meta.concept_id, e.relation(), id, e.weight_q15, u64::from(meta.edge_start) + j as u64, true));
                }
            }
        }
        facts
    }
}
