//! Finds the facts that contradict each other in a set of knowledge images. Only general rules:
//! no word, fact or pair is named here.

use std::collections::{HashMap, HashSet};

use storage_mmap::Relation;

use super::{Conflict, Kind, Side};
use crate::fact::{Fact, merge};
use crate::graph::Graph;

/// ConceptNet's negative relations, with the relation each denies. They count as evidence
/// against a fact and are never answers.
pub const NEGATIVE: [(&str, Relation); 2] = [("NotHasProperty", Relation::HasProperty), ("NotCapableOf", Relation::CapableOf)];

/// Negative facts by (from, denied relation, to), lower case.
pub type Negatives = HashMap<(String, Relation, String), Side>;

const READ: [Relation; 6] = [Relation::HasProperty, Relation::CapableOf, Relation::IsA, Relation::Synonym, Relation::Antonym, Relation::DistinctFrom];

/// What every image says about one name, merged.
fn about(graphs: &[&Graph], name: &str) -> Vec<Fact> {
    let ids = |g: &&Graph| g.resolve_exact(name).map(|_| g.resolve_all(name)).unwrap_or_default();
    merge(graphs.iter().flat_map(|g| ids(g).into_iter().flat_map(|id| g.outgoing(id, &READ))).collect())
}

/// Both tagged with word senses, and none in common: they are about different things.
fn other_sense(a: &Fact, b: &Fact) -> bool {
    a.sense != 0 && b.sense != 0 && a.sense & b.sense == 0
}

/// Every conflict in the images, in name order, on all cores.
pub fn detect(graphs: &[&Graph], negatives: &Negatives) -> Vec<Conflict> {
    let mut names: Vec<String> = graphs.iter().flat_map(|g| g.ids().into_iter().map(|id| g.name(id).to_lowercase())).collect();
    names.sort_unstable();
    names.dedup();
    let threads = std::thread::available_parallelism().map_or(1, usize::from);
    std::thread::scope(|s| {
        let parts: Vec<_> = names.chunks(names.len().div_ceil(threads).max(1)).map(|part| s.spawn(move || among(graphs, negatives, part))).collect();
        parts.into_iter().flat_map(|p| p.join().expect("no panics")).collect()
    })
}

/// The conflicts of these names.
fn among(graphs: &[&Graph], negatives: &Negatives, names: &[String]) -> Vec<Conflict> {
    let mut opposites: HashMap<String, HashSet<String>> = HashMap::new();
    let mut out = Vec::new();
    for name in names {
        let facts = about(graphs, name);
        let of = |r: Relation| facts.iter().filter(move |f| f.relation == r);
        let to = |r: Relation, y: &str| of(r).find(|f| f.to.eq_ignore_ascii_case(y));
        let clash = |kind, a: &Fact, b: &Fact| (!other_sense(a, b)).then(|| Conflict::new(kind, Side::of(a), Side::of(b)));
        let has: Vec<&Fact> = of(Relation::HasProperty).collect();
        for (i, a) in has.iter().enumerate().filter(|_| has.len() > 1) {
            let y = a.to.to_lowercase();
            let against = opposites.entry(y.clone()).or_insert_with(|| about(graphs, &y).into_iter().filter(|f| f.relation == Relation::Antonym).map(|f| f.to.to_lowercase()).collect());
            out.extend(has[i + 1..].iter().filter(|b| against.contains(&b.to.to_lowercase())).filter_map(|b| clash(Kind::Opposite, a, b)));
        }
        for a in of(Relation::Synonym).filter(|a| *name < a.to.to_lowercase()) {
            if let Some(b) = to(Relation::Antonym, &a.to) {
                out.extend(clash(Kind::SynonymAntonym, a, b));
            }
        }
        for a in of(Relation::IsA) {
            if let Some(b) = to(Relation::Antonym, &a.to).or_else(|| to(Relation::DistinctFrom, &a.to)) {
                out.extend(clash(Kind::IsADistinct, a, b));
            }
            if *name < a.to.to_lowercase()
                && let Some(b) = about(graphs, &a.to).iter().find(|b| b.relation == Relation::IsA && b.to.eq_ignore_ascii_case(name))
            {
                out.push(Conflict::new(Kind::IsABoth, Side::of(a), Side::of(b)));
            }
        }
        for a in facts.iter() {
            if let Some(n) = negatives.get(&(name.clone(), a.relation, a.to.to_lowercase())) {
                out.push(Conflict::new(Kind::Negative, Side::of(a), n.clone()));
            }
        }
    }
    out
}
