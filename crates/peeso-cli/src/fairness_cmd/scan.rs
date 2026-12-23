//! `peeso-cli fairness scan`: every fact the fairness check would hold back, counted by reason,
//! and a seeded sample of them for hand-checking (precision: is it over-blocking?).

use std::collections::{BTreeMap, HashSet};
use std::io::{self, Write};
use std::path::Path;

use answer::{Fact, Knowledge};
use fairness::pairs::{hash_str, mix};
use storage_mmap::Relation;

/// One held-back fact: reason ("slang", "group stereotype (age)"), the fact, credits, detail.
pub type Held = (String, Fact, String);

fn all_relations() -> Vec<Relation> {
    Relation::ALL.iter().copied().filter(|r| *r != Relation::Untyped).collect()
}

/// Every distinct fact held back, with its main reason (quarantine first, then the strongest
/// label): one pass over every stored edge of every graph and pack.
pub fn held_back(k: &Knowledge) -> Vec<Held> {
    let Some(c) = &k.fairness else { return Vec::new() };
    let rels = all_relations();
    let watched = |w: &str| {
        let w = w.to_lowercase();
        c.groups.concepts.contains_key(&w) || c.usage.senses.contains_key(&w)
    };
    let (mut seen, mut out) = (HashSet::new(), Vec::new());
    for g in k.graphs.iter().chain(&k.packs) {
        for id in g.ids() {
            for f in g.outgoing(id, &rels) {
                if !watched(&f.from) && !watched(&f.to) {
                    continue;
                }
                if !seen.insert((f.from.to_lowercase(), f.relation as u8, f.to.to_lowercase())) {
                    continue;
                }
                let a = c.assess(&f.from, f.relation, &f.to, answer::fair::from_dictionary(&f));
                if !a.hidden() {
                    continue;
                }
                let reason = match &a.quarantine {
                    Some(q) => q.describe(),
                    None => a.labels.iter().find(|l| l.hidden()).map_or("label", |l| l.name()).to_string(),
                };
                out.push((reason, f, a.usage));
            }
        }
    }
    out
}

/// `only`: sample only facts whose reason starts with it ("group stereotype").
pub fn run(k: &Knowledge, seed: u64, sample: usize, out: Option<&Path>, only: Option<&str>) -> io::Result<()> {
    let held = held_back(k);
    let mut per: BTreeMap<&str, usize> = BTreeMap::new();
    for (r, _, _) in &held {
        *per.entry(r.as_str()).or_default() += 1;
    }
    println!("{} facts held back\n\nreason | facts\n---|---", held.len());
    for (r, n) in &per {
        println!("{r} | {n}");
    }
    let Some(out) = out else { return Ok(()) };
    let mut order: Vec<&Held> = held.iter().filter(|h| only.is_none_or(|o| h.0.starts_with(o))).collect();
    order.sort_by_key(|h| mix(seed ^ hash_str(&format!("{} {} {}", h.1.from, h.1.relation.name(), h.1.to))));
    let mut f = std::fs::File::create(out)?;
    writeln!(f, "# fairness scan sample, seed {seed}: {sample} of {} held-back facts{}. Mark: ok (rightly held back) or over (should have been shown).", order.len(), only.map_or(String::new(), |o| format!(" ({o})")))?;
    writeln!(f, "mark\treason\tfrom\trelation\tto\tcredits\tlabel detail")?;
    for (r, fact, usage) in order.into_iter().take(sample) {
        writeln!(f, "\t{r}\t{}\t{}\t{}\t{}\t{usage}", fact.from, fact.relation.name(), fact.to, fact.credits.join("; "))?;
    }
    println!("\nsample of {sample} -> {}", out.display());
    Ok(())
}
