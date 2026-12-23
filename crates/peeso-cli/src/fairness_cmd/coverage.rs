//! `peeso-cli fairness coverage`: what the knowledge knows little about. Per category of the
//! group list: how many of its concepts the knowledge has at all, and how many facts each has;
//! the concepts with the fewest facts are listed, so missing points of view can be seen.

use std::collections::BTreeMap;

use answer::Knowledge;
use storage_mmap::Relation;

fn facts_about(k: &Knowledge, w: &str) -> usize {
    let rels: Vec<Relation> = Relation::ALL.iter().copied().filter(|r| *r != Relation::Untyped).collect();
    k.graphs.iter().map(|g| g.resolve_all(w).into_iter().map(|id| g.outgoing(id, &rels).len() + g.incoming(id, &rels).len()).sum::<usize>()).sum()
}

pub fn report(k: &Knowledge, fewest: usize) -> String {
    let Some(c) = &k.fairness else { return "fairness check is off\n".into() };
    let mut out = String::from("# Coverage of groups of people\n\nFacts per group concept (incoming and outgoing, every relation, before the fairness check), by category.\n\ncategory | concepts listed | known | none known | median facts | top 10% hold\n---|---|---|---|---|---\n");
    let mut lows: BTreeMap<&str, Vec<(usize, &str)>> = BTreeMap::new();
    for (cat, concepts) in &c.groups.categories {
        let mut counts: Vec<(usize, &str)> = concepts.iter().map(|g| (facts_about(k, g), g.as_str())).collect();
        counts.sort();
        let known: Vec<usize> = counts.iter().map(|x| x.0).filter(|&n| n > 0).collect();
        let total: usize = known.iter().sum();
        let top: usize = known.iter().rev().take(known.len().div_ceil(10)).sum();
        let median = known.get(known.len() / 2).copied().unwrap_or(0);
        let share = if total == 0 { 0.0 } else { 100.0 * top as f64 / total as f64 };
        out.push_str(&format!("{cat} | {} | {} | {} | {median} | {share:.0}% of its facts\n", concepts.len(), known.len(), concepts.len() - known.len()));
        lows.insert(cat, counts.into_iter().filter(|x| x.0 > 0).take(fewest).collect());
    }
    out.push_str("\n## Facts per branch\n\nWithin a category, by the WordNet branch a concept is under (for nationality: a continent's or a country's inhabitants). Branches with fewer than 4 known concepts are left out.\n\ncategory | branch | known concepts | facts | facts per concept\n---|---|---|---|---\n");
    let mut branches: BTreeMap<(&str, &str), (usize, usize)> = BTreeMap::new();
    for (cat, concepts) in &c.groups.categories {
        for g in concepts {
            let n = facts_about(k, g);
            if n == 0 {
                continue;
            }
            let b = c.groups.branch.get(g).map_or("-", String::as_str);
            let e = branches.entry((cat.as_str(), b)).or_default();
            e.0 += 1;
            e.1 += n;
        }
    }
    let mut rows: Vec<_> = branches.into_iter().filter(|x| x.1.0 >= 4).collect();
    rows.sort_by(|a, b| a.0.0.cmp(b.0.0).then((b.1.1 * a.1.0).cmp(&(a.1.1 * b.1.0))));
    for ((cat, b), (n, f)) in rows {
        out.push_str(&format!("{cat} | {b} | {n} | {f} | {:.1}\n", f as f64 / n as f64));
    }
    out.push_str(&format!("\n## Known concepts with the fewest facts ({fewest} per category)\n\n"));
    for (cat, v) in lows {
        let list: Vec<String> = v.iter().map(|(n, g)| format!("{g} ({n})")).collect();
        out.push_str(&format!("- **{cat}:** {}\n", list.join(", ")));
    }
    out
}
