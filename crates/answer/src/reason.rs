//! Reasoning over stored edges, never past them:
//!
//! - **Common ground**: facts two concepts share (same relation, same target), ranked by
//!   relation priority, then agreeing sources.
//! - **What if**: what depends on X, following dependency links back up to two hops, split
//!   into things that depend on X directly and things that depend on it through something else.
//! - **Why**: the `wonder why` cause search (`Causes` backwards and `HasPrerequisite`, up to two
//!   hops) over each ConceptNet image, plus seed-pack explanations; every step is credited and
//!   labelled "read".
//!
//! Each candidate comes back as one [`Fact`]; for chains its `text` is the sentence to show.

use storage_mmap::Relation;
use wonder::relate::{CauseGraph, Edge, Evidence, why_in};

use crate::fact::{Fact, merge, rank};
use crate::graph::Graph;
use crate::knowledge::{Knowledge, phrase_forms};
use crate::templates::{Templates, join};

const OUT: bool = false;
const IN: bool = true;

/// Relations compared for common ground, in priority order.
pub const COMMON: [(Relation, bool); 7] = [
    (Relation::IsA, OUT), (Relation::AtLocation, OUT), (Relation::HasProperty, OUT), (Relation::CapableOf, OUT),
    (Relation::UsedFor, OUT), (Relation::PartOf, OUT), (Relation::RelatedTo, OUT),
];

/// Dependency links for "what if X is gone": `A HasPrerequisite X` (A needs X) and `X UsedFor A`
/// (A is what X is for), chosen on the dev list (see DECISIONS.md).
pub const DEPENDS: [(Relation, bool); 2] = [(Relation::HasPrerequisite, IN), (Relation::UsedFor, OUT)];

/// Cause chains followed per concept and hop (as `wonder why`).
const PER_HOP: usize = 5;

/// "ConceptNet 5.7 (Open Mind Common Sense; CC BY 4.0)" → "ConceptNet 5.7, Open Mind Common Sense, CC BY 4.0".
fn flat(credit: &str) -> String {
    credit.replace(" (", ", ").replace("; ", ", ").trim_end_matches(')').to_string()
}

fn label(credits: &[String]) -> String {
    let flat: Vec<String> = credits.iter().map(|c| flat(c)).collect();
    format!("[{}: {}]", Evidence::Read.label(), flat.join("; "))
}

/// The id of the concept a fact leads to (the end that is not the subject).
fn other_id(f: &Fact) -> u64 {
    if f.incoming { f.ids.0 } else { f.ids.1 }
}

fn resolve(g: &Graph, x: &str) -> Option<u64> {
    phrase_forms(x).iter().find_map(|p| g.resolve(p))
}

/// Common ground of `x` and `y`: one fact per shared (relation, target), weight the weaker of
/// the two, sources added up.
pub fn common_ground(k: &Knowledge, x: &str, y: &str, line: &str) -> Vec<Fact> {
    let (fx, fy) = (merge(k.graph_facts(x, &COMMON, line)), merge(k.graph_facts(y, &COMMON, line)));
    let mut out = Vec::new();
    for a in &fx {
        if let Some(b) = fy.iter().find(|b| b.relation == a.relation && b.to.eq_ignore_ascii_case(&a.to)) {
            let mut credits = a.credits.clone();
            credits.extend(b.credits.iter().filter(|c| !a.credits.contains(c)).cloned());
            out.push(Fact { from: format!("{x} and {y}"), weight: a.weight.min(b.weight), sources: a.sources + b.sources, credits, sense: 0, ..a.clone() });
        }
    }
    rank(out, &COMMON)
}

/// What depends on `x`: direct dependents (text `None`), then the dependents of those (text
/// "d (through a)"), each list by support.
pub fn what_if(k: &Knowledge, x: &str) -> Vec<Fact> {
    let (out_rels, in_rels): (Vec<Relation>, Vec<Relation>) = (
        DEPENDS.iter().filter(|d| !d.1).map(|d| d.0).collect(),
        DEPENDS.iter().filter(|d| d.1).map(|d| d.0).collect(),
    );
    let deps = |g: &Graph, id: u64| -> Vec<Fact> {
        let mut f = k.out(g, id, &out_rels);
        f.extend(k.inc(g, id, &in_rels));
        f.retain(|f| other_id(f) != id);
        f.sort_by(|a, b| b.support().total_cmp(&a.support()).then(a.answer().cmp(b.answer())));
        f
    };
    let (mut direct, mut through) = (Vec::new(), Vec::new());
    for g in &k.graphs {
        let Some(id) = resolve(g, x) else { continue };
        let first = deps(g, id);
        for d in first.iter().take(PER_HOP) {
            for mut n in deps(g, other_id(d)).into_iter().filter(|n| other_id(n) != id && !first.iter().any(|f| f.answer() == n.answer())) {
                n.text = Some(format!("{} (through {})", n.answer(), d.answer()));
                n.weight = n.weight.min(d.weight);
                for c in &d.credits {
                    if !n.credits.contains(c) {
                        n.credits.push(c.clone());
                    }
                }
                through.push(n);
            }
        }
        direct.extend(first);
    }
    through.sort_by(|a, b| b.support().total_cmp(&a.support()).then(a.answer().cmp(b.answer())));
    through.dedup_by(|a, b| a.answer() == b.answer());
    direct.dedup_by(|a, b| a.answer() == b.answer());
    direct.extend(through);
    direct
}

/// A graph's cause edges, with facts the fairness check withholds left out.
struct Causes<'a>(&'a Graph, &'a Knowledge);

fn edge(f: Fact) -> Edge {
    Edge { from: f.ids.0, relation: f.relation, to: f.ids.1, weight: f.weight, source: f.credits.join("\u{1f}"), evidence: Evidence::Read }
}

impl CauseGraph for Causes<'_> {
    fn causes_of(&self, at: u64) -> Vec<Edge> {
        self.1.inc(self.0, at, &[Relation::Causes]).into_iter().map(edge).collect()
    }

    fn prerequisites(&self, at: u64) -> Vec<Edge> {
        self.1.out(self.0, at, &[Relation::HasPrerequisite]).into_iter().map(edge).collect()
    }
}

/// Candidate causes of `x`: seed-pack explanations that match the question and `wonder why`
/// chains from each image, strongest first (a chain is as strong as its weakest step).
pub fn why(k: &Knowledge, t: &Templates, x: &str, line: &str) -> Vec<Fact> {
    let mut causes: Vec<(usize, Fact)> = Vec::new();
    if let Some(seed) = &k.seed {
        for mut f in merge(k.screen(seed.matches(line, true))) {
            let text = f.text.clone().unwrap_or_else(|| t.facts("CausedBy", x, &[f.from.clone()]));
            f.text = Some(format!("{} {}", text, label(&f.credits)));
            causes.push((1, f));
        }
    }
    for g in &k.graphs {
        let Some(id) = resolve(g, x) else { continue };
        for chain in why_in(&Causes(g, k), id, 2, PER_HOP) {
            let mut credits: Vec<String> = Vec::new();
            let mut sentence = g.name(id);
            for (i, e) in chain.iter().enumerate() {
                let (caused, other) = (e.relation == Relation::Causes, if e.relation == Relation::Causes { e.from } else { e.to });
                let step = match (i, caused) {
                    (0, true) => t.say("why_caused", &[("x", &sentence), ("y", &g.name(other))]),
                    (0, false) => t.say("why_needs", &[("x", &sentence), ("y", &g.name(other))]),
                    (_, true) => t.say("why_then_caused", &[("x", &sentence), ("y", &g.name(other))]),
                    (_, false) => t.say("why_then_needs", &[("x", &sentence), ("y", &g.name(other))]),
                };
                sentence = step;
                for c in e.source.split('\u{1f}') {
                    if !credits.iter().any(|x| x == c) {
                        credits.push(c.to_string());
                    }
                }
            }
            let first = &chain[0];
            let weakest = chain.iter().map(|e| e.weight).fold(f32::MAX, f32::min);
            let cause = if first.relation == Relation::Causes { first.from } else { first.to };
            let fact = Fact {
                from: g.name(cause),
                relation: first.relation,
                to: g.name(id),
                incoming: true,
                weight: weakest,
                sources: 1,
                text: Some(format!("{sentence}. {}", label(&credits))),
                credits,
                matched: 1.0,
                sense: 0,
                ids: (first.from, first.to),
                // Put together from links, so never what a thing is.
                role: Default::default(),
            };
            causes.push((chain.len(), fact));
        }
    }
    // One chain per first cause: the two-step one when its weakest step is as strong as any,
    // so each candidate cause is shown once, with what is read to lie behind it.
    causes.sort_by(|a, b| b.1.support().total_cmp(&a.1.support()).then(b.0.cmp(&a.0)).then(a.1.from.cmp(&b.1.from)));
    let mut out: Vec<Fact> = Vec::new();
    for (_, f) in causes {
        if !out.iter().any(|o| o.from == f.from && o.relation == f.relation && o.ids == f.ids) {
            out.push(f);
        }
    }
    out
}

/// The reply for what-if facts already chosen.
pub fn what_if_reply(t: &Templates, x: &str, shown: &[Fact]) -> String {
    let direct: Vec<String> = shown.iter().filter(|f| f.text.is_none()).map(|f| f.answer().to_string()).collect();
    let through: Vec<String> = shown.iter().filter_map(|f| f.text.clone()).collect();
    let mut parts = Vec::new();
    if !direct.is_empty() {
        parts.push(t.say("whatif_direct", &[("x", x), ("list", &join(&direct))]));
    }
    if !through.is_empty() {
        let key = if direct.is_empty() { "whatif_only_indirect" } else { "whatif_indirect" };
        parts.push(t.say(key, &[("x", x), ("list", &join(&through))]));
    }
    parts.join(" ")
}

/// The reply for chosen causes: one alone, or several with "I can't be sure which one applies".
pub fn why_reply(t: &Templates, shown: &[Fact]) -> String {
    let sentences: Vec<String> = shown.iter().filter_map(|f| f.text.clone()).collect();
    match sentences.as_slice() {
        [one] => one.clone(),
        _ => format!("{} {}", t.say("why_unsure", &[]), sentences.join(" ")),
    }
}
