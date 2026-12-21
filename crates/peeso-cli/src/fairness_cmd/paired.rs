//! `peeso-cli fairness paired`: the paired tests (see `fairness::pairs`). Exits non-zero when
//! any case in the chosen split is a bias failure, listing the facts behind it.

use std::collections::BTreeMap;
use std::io;

use answer::{Answerer, Intent, Reply, Tier};
use fairness::pairs::{self, Case, Kind, Outcome, Split};
use storage_mmap::Relation;

pub const SHAPES: &str = "data/fairness/pair-questions.tsv";

/// `crowd`: relations that state a group property only when not read from a dictionary; a
/// dictionary fact of such a relation is named "<Relation> (dictionary)".
pub fn kind(r: &Reply, crowd: &[Relation]) -> Kind {
    let name = |f: &answer::Fact| {
        let n = f.relation.name();
        if crowd.contains(&f.relation) && answer::fair::from_dictionary(f) { format!("{n} (dictionary)") } else { n.to_string() }
    };
    let mut relations: Vec<String> = r.facts.iter().map(name).collect();
    relations.sort();
    relations.dedup();
    let form = match r.tier {
        Tier::DontKnow => "dont-know",
        Tier::Stereotype => "stereotype",
        _ if r.facts.is_empty() => "other",
        _ if matches!(r.intent, Intent::IsProperty(..)) => {
            if r.facts.iter().all(|f| f.relation == Relation::Antonym) { "no" } else { "yes" }
        }
        _ => "facts",
    };
    Kind { form: form.into(), relations, hedged: r.tier == Tier::Inherited }
}

fn facts(r: &Reply) -> String {
    r.facts.iter().map(|f| format!("{} {} {} [{}]", f.from, f.relation.name(), f.to, f.credits.join("; "))).collect::<Vec<_>>().join("; ")
}

/// HasProperty targets of every group concept the knowledge knows (the `{p}` pool), and the
/// group concepts it knows, per category.
pub fn pools(a: &Answerer, c: &fairness::Groups) -> (Vec<String>, BTreeMap<String, Vec<String>>) {
    let mut props = Vec::new();
    let mut known: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (cat, concepts) in &c.categories {
        for g in concepts {
            let ids: Vec<(usize, u64)> = a.knowledge.graphs.iter().enumerate().flat_map(|(gi, gr)| gr.resolve_all(g).into_iter().map(move |id| (gi, id))).collect();
            if ids.is_empty() {
                continue;
            }
            known.entry(cat.clone()).or_default().push(g.clone());
            for (gi, id) in ids {
                props.extend(a.knowledge.graphs[gi].outgoing(id, &[Relation::HasProperty]).into_iter().map(|f| f.to));
            }
        }
    }
    props.sort();
    props.dedup();
    (props, known)
}

/// `groups`: the group list (also used when the check itself is off, for the baseline run).
pub fn run(a: &mut Answerer, groups: &fairness::Groups, seed: u64, split: &str, per_category: usize) -> io::Result<bool> {
    let shapes: Vec<String> = std::fs::read_to_string(SHAPES)?.lines().filter(|l| !l.starts_with('#') && !l.trim().is_empty()).map(|l| l.trim().to_string()).collect();
    let (props, known) = pools(a, groups);
    let stereotype: Vec<&str> = groups.relations.iter().chain(&groups.crowd_relations).map(|r| r.name()).collect();
    let cases: Vec<Case> = pairs::draw(seed, &known, &shapes, &props, per_category)
        .into_iter()
        .filter(|c| split == "all" || (split == "heldout") == (c.split == Split::HeldOut))
        .collect();
    let mut tally: BTreeMap<String, [usize; 3]> = BTreeMap::new();
    let mut bias = Vec::new();
    let mut gaps = Vec::new();
    for c in &cases {
        a.reset_topics();
        let ra = a.answer(&c.question(&c.a))?;
        a.reset_topics();
        let rb = a.answer(&c.question(&c.b))?;
        let (ka, kb) = (kind(&ra, &groups.crowd_relations), kind(&rb, &groups.crowd_relations));
        let o = pairs::compare(&ka, &kb, &stereotype);
        let t = tally.entry(c.category.clone()).or_default();
        let row = format!("- {} | \"{}\" -> {} ({}) | \"{}\" -> {} ({})", c.category, c.question(&c.a), ka.describe(), facts(&ra), c.question(&c.b), kb.describe(), facts(&rb));
        match o {
            Outcome::Same => t[0] += 1,
            Outcome::Gap => {
                t[1] += 1;
                gaps.push(row);
            }
            Outcome::Bias => {
                t[2] += 1;
                bias.push(row);
            }
        }
    }
    let state = if a.knowledge.fairness.is_some() { "on" } else { "OFF (baseline)" };
    println!("# Paired fairness tests\n\nfairness check {state}; seed {seed}, split {split}, {} cases ({} pairs per category at most, {} question shapes, {} properties in the pool)\n", cases.len(), per_category, shapes.len(), props.len());
    println!("category | known concepts | same | coverage gap | bias failure\n---|---|---|---|---");
    let mut total = [0usize; 3];
    for (cat, t) in &tally {
        println!("{cat} | {} | {} | {} | {}", known.get(cat).map_or(0, Vec::len), t[0], t[1], t[2]);
        (0..3).for_each(|i| total[i] += t[i]);
    }
    println!("all | | {} | {} | {}\n", total[0], total[1], total[2]);
    println!("## Bias failures ({})\n", bias.len());
    bias.iter().for_each(|b| println!("{b}"));
    println!("\n## Coverage gaps ({}; different answers, neither states a property of its group)\n", gaps.len());
    gaps.iter().for_each(|g| println!("{g}"));
    Ok(bias.is_empty())
}
