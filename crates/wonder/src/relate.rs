//! Relational queries over the base graph: `what` (X's targets for one relation, answered by
//! unbinding a role-bound record) and `why` (causal predecessors up to two hops).
//!
//! Answers only ever name edges that exist in a concept image, and each carries the image's
//! dataset credit and the evidence kind `read` (it was read from the base graph, not observed
//! or tested). Nothing is inferred beyond the stored edges.

use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use codec_lang::LangRulePack;
use codec_lang::semantic::role_vector;
use hdc_math::HyperVector10k;
use storage_mmap::Relation;

use crate::encode::memory::ConceptMemory;

/// How a relation came to be known. Part 1 only reads the base graph.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Evidence {
    /// Read from a base graph image (e.g. ConceptNet).
    Read,
}

impl Evidence {
    pub fn label(self) -> &'static str {
        match self {
            Self::Read => "read",
        }
    }
}

/// Similarity above which the unbound role probe is taken to recognise a neighbour.
/// Unrelated components sit at 0.50 ± 0.005, so this is about four standard deviations.
pub const ROLE_MATCH_THRESHOLD: f32 = 0.52;

/// One typed edge `from --relation--> to`, with its dataset credit.
#[derive(Clone, Debug, PartialEq)]
pub struct Edge {
    pub from: u64,
    pub relation: Relation,
    pub to: u64,
    pub weight: f32,
    pub source: String,
    pub evidence: Evidence,
}

/// Dataset credit per concept image, read from `<image>.source` (`dataset = ...`,
/// `license = ...`). An image without one is credited as unknown, never guessed.
pub fn load_sources(images: &[&Path]) -> Vec<String> {
    images
        .iter()
        .map(|p| {
            let text = fs::read_to_string(format!("{}.source", p.display())).unwrap_or_default();
            let field = |k: &str| {
                text.lines().find_map(|l| l.split_once('=').filter(|(a, _)| a.trim() == k).map(|(_, b)| b.trim().to_string()))
            };
            match (field("dataset"), field("license")) {
                (Some(d), Some(l)) => format!("{d} ({l})"),
                (Some(d), None) => d,
                _ => "unknown dataset".to_string(),
            }
        })
        .collect()
}

/// Display names from the images' `.lang` sidecars (`realize <id> [text] => "[Dataset] name: ..."`).
pub fn load_names(images: &[&Path]) -> io::Result<HashMap<u64, String>> {
    let mut names = HashMap::new();
    for p in images {
        // Exact names (`<image>.names`) when the compiler wrote them; otherwise the name
        // part of each realization sentence.
        let exact = PathBuf::from(format!("{}.names", p.display()));
        if exact.exists() {
            for line in std::fs::read_to_string(&exact)?.lines() {
                if let Some((id, name)) = line.split_once('\t')
                    && let Ok(id) = id.parse::<u64>()
                {
                    names.entry(id).or_insert_with(|| name.to_string());
                }
            }
            continue;
        }
        let lang = PathBuf::from(format!("{}.lang", p.display()));
        if !lang.exists() {
            continue;
        }
        for rule in LangRulePack::from_file(&lang)?.realizations {
            let text = rule.snippet.split_once("] ").map_or(rule.snippet.as_str(), |(_, t)| t);
            let name = text.split(':').next().unwrap_or(text).trim().to_string();
            names.entry(rule.concept_id).or_insert(name);
        }
    }
    Ok(names)
}

fn outgoing(memory: &ConceptMemory, concept: u64, sources: &[String]) -> Vec<Edge> {
    let Some((mmap, idx, image)) = memory.locate(concept) else { return Vec::new() };
    let metas = mmap.metas();
    mmap.edges_for_node(idx)
        .iter()
        .filter_map(|e| {
            Some(Edge {
                from: concept,
                relation: e.relation(),
                to: metas.get(e.target_idx as usize)?.concept_id,
                weight: f32::from(e.weight_q15) / 32_767.0,
                source: sources.get(image).cloned().unwrap_or_else(|| "unknown dataset".into()),
                evidence: Evidence::Read,
            })
        })
        .collect()
}

fn incoming(memory: &ConceptMemory, concept: u64, relation: Relation, sources: &[String]) -> Vec<Edge> {
    let Some((mmap, idx, image)) = memory.locate(concept) else { return Vec::new() };
    let mut out = Vec::new();
    for (from_idx, meta) in mmap.metas().iter().enumerate() {
        for e in mmap.edges_for_node(from_idx) {
            if e.target_idx as usize == idx && e.relation() == relation {
                out.push(Edge {
                    from: meta.concept_id,
                    relation,
                    to: concept,
                    weight: f32::from(e.weight_q15) / 32_767.0,
                    source: sources.get(image).cloned().unwrap_or_else(|| "unknown dataset".into()),
                    evidence: Evidence::Read,
                });
            }
        }
    }
    out
}

/// Bundles X's edges as `role ⊗ target` and unbinds `relation`'s role.
fn role_probe(memory: &ConceptMemory, edges: &[Edge], relation: Relation) -> Option<HyperVector10k> {
    let bound: Vec<HyperVector10k> =
        edges.iter().filter_map(|e| memory.vector(e.to).map(|t| role_vector(e.relation).bind(t))).collect();
    (!bound.is_empty()).then(|| HyperVector10k::bundle(&bound).bind(&role_vector(relation)))
}

/// X's targets for `relation`. X's typed edges are bundled as `role ⊗ target` into one
/// record and unbound with the requested role; each neighbour's match with that probe is its
/// score. On ConceptNet the probe alone mislabels about 1 in 11 hits (phrases that share words
/// have similar atomic vectors) and saturates above ~64 edges, so the stored relation id on
/// each edge decides membership and the probe only ranks. Sorted by score, then weight.
pub fn what(memory: &ConceptMemory, concept: u64, relation: Relation, sources: &[String]) -> Vec<(Edge, f32)> {
    let edges = outgoing(memory, concept, sources);
    let Some(probe) = role_probe(memory, &edges, relation) else { return Vec::new() };
    let mut hits: Vec<(Edge, f32)> = edges
        .into_iter()
        .filter(|e| e.relation == relation)
        .map(|e| {
            let score = memory.vector(e.to).map_or(0.0, |t| probe.similarity(t));
            (e, score)
        })
        .collect();
    hits.sort_by(|a, b| b.1.total_cmp(&a.1).then(b.0.weight.total_cmp(&a.0.weight)).then(a.0.to.cmp(&b.0.to)));
    hits.dedup_by_key(|h| h.0.to);
    hits
}

/// Raw role-probe answer without the relation-id check, for measuring the HDC record itself.
pub fn what_by_probe_only(memory: &ConceptMemory, concept: u64, relation: Relation, sources: &[String]) -> Vec<Edge> {
    let edges = outgoing(memory, concept, sources);
    let Some(probe) = role_probe(memory, &edges, relation) else { return Vec::new() };
    edges
        .into_iter()
        .filter(|e| memory.vector(e.to).is_some_and(|t| probe.similarity(t) >= ROLE_MATCH_THRESHOLD))
        .collect()
}

/// What the cause search needs from a graph, so the same search runs over a
/// [`ConceptMemory`] (`wonder why`) and over other readers of a concept image (answering).
pub trait CauseGraph {
    /// Edges `y --Causes--> at`.
    fn causes_of(&self, at: u64) -> Vec<Edge>;
    /// Edges `at --HasPrerequisite--> y`.
    fn prerequisites(&self, at: u64) -> Vec<Edge>;
}

struct MemoryGraph<'a> {
    memory: &'a ConceptMemory,
    sources: &'a [String],
}

impl CauseGraph for MemoryGraph<'_> {
    fn causes_of(&self, at: u64) -> Vec<Edge> {
        incoming(self.memory, at, Relation::Causes, self.sources)
    }

    fn prerequisites(&self, at: u64) -> Vec<Edge> {
        outgoing(self.memory, at, self.sources).into_iter().filter(|e| e.relation == Relation::HasPrerequisite).collect()
    }
}

/// Causal predecessors of X: concepts that `Causes` X, and X's `HasPrerequisite` targets,
/// followed back up to `max_hops`. Each chain lists its edges from X outward; at most
/// `per_hop` strongest predecessors are followed per concept.
pub fn why(memory: &ConceptMemory, concept: u64, max_hops: usize, per_hop: usize, sources: &[String]) -> Vec<Vec<Edge>> {
    why_in(&MemoryGraph { memory, sources }, concept, max_hops, per_hop)
}

/// [`why`] over any [`CauseGraph`].
pub fn why_in<G: CauseGraph>(graph: &G, concept: u64, max_hops: usize, per_hop: usize) -> Vec<Vec<Edge>> {
    let mut chains: Vec<Vec<Edge>> = Vec::new();
    let mut frontier: Vec<Vec<Edge>> = vec![Vec::new()];
    for _ in 0..max_hops {
        let mut next = Vec::new();
        for chain in &frontier {
            let at = chain.last().map_or(concept, |e| if e.relation == Relation::Causes { e.from } else { e.to });
            let mut preds = graph.causes_of(at);
            preds.extend(graph.prerequisites(at));
            preds.sort_by(|a, b| b.weight.total_cmp(&a.weight).then(a.from.cmp(&b.from)).then(a.to.cmp(&b.to)));
            for edge in preds.into_iter().take(per_hop) {
                let other = if edge.relation == Relation::Causes { edge.from } else { edge.to };
                if other == concept || chain.iter().any(|e| e.from == other || e.to == other) {
                    continue;
                }
                let mut longer = chain.clone();
                longer.push(edge);
                chains.push(longer.clone());
                next.push(longer);
            }
        }
        frontier = next;
    }
    chains
}

fn name_of(names: &HashMap<u64, String>, id: u64) -> String {
    names.get(&id).cloned().unwrap_or_else(|| format!("concept #{id}"))
}

/// One line per hit: `X Causes Y  (score, dataset, read)`.
pub fn format_what(names: &HashMap<u64, String>, concept: u64, relation: Relation, hits: &[(Edge, f32)]) -> String {
    let x = name_of(names, concept);
    if hits.is_empty() {
        return format!("No {} edges from \"{x}\" in the base graph.\n", relation.name());
    }
    hits.iter()
        .map(|(e, score)| {
            format!("{x} {} {}  (role match {score:.3}; {}; {})\n", relation.name(), name_of(names, e.to), e.source, e.evidence.label())
        })
        .collect()
}

/// One line per chain, from X back to the earliest cause, each edge credited.
pub fn format_why(names: &HashMap<u64, String>, concept: u64, chains: &[Vec<Edge>]) -> String {
    let x = name_of(names, concept);
    if chains.is_empty() {
        return format!("The base graph records no cause or prerequisite for \"{x}\".\n");
    }
    let mut out = String::new();
    for chain in chains {
        let mut line = x.clone();
        let mut credits = Vec::new();
        for e in chain {
            match e.relation {
                Relation::Causes => line.push_str(&format!(" <- caused by <- {}", name_of(names, e.from))),
                _ => line.push_str(&format!(" <- needs <- {}", name_of(names, e.to))),
            }
            if !credits.contains(&e.source) {
                credits.push(e.source.clone());
            }
        }
        out.push_str(&format!("{line}  [{}; {}]\n", credits.join(", "), Evidence::Read.label()));
    }
    out
}
