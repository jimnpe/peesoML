//! Random facts for a person to read (dataset checklist, "Correctness"): half links, half numbers.

use std::collections::HashMap;

use wikidata::concept_id;

use crate::check::{number, too_early, which};
use crate::image::Graph;

/// `n` of `list`, chosen by the hash of the seed and each one's text, so the choice doesn't
/// depend on the order.
fn draw(mut list: Vec<[String; 4]>, n: usize, seed: u64) -> Vec<[String; 4]> {
    list.sort_by_cached_key(|r| concept_id(&format!("{}/{seed}", r.join("\t"))));
    list.truncate(n);
    list
}

/// A Markdown table of `n` facts.
pub fn facts(g: &Graph, years: &HashMap<String, i64>, n: usize, seed: u64) -> String {
    let (which, flags) = (which(g), too_early(g, years));
    let shown = |i: usize| which[i].as_ref().map_or_else(|| g.labels[i].clone(), |w| format!("{} ({w})", g.labels[i]));
    let links = g.edges.iter().filter(|(k, _)| k.2 != "Synonym").map(|(k, (_, credit))| {
        let warning = flags.get(k).map(|f| format!(" ⚠ {f}")).unwrap_or_default();
        [shown(k.0), k.2.clone(), shown(k.1) + &warning, credit.join("; ")]
    });
    let numbers = g.numbers.iter().map(|x| [shown(x.node), x.measure.clone(), number(x.value, &x.unit), x.credit.clone()]);
    let mut out = String::from("| Thing | Fact | Value | Credit |\n|---|---|---|---|\n");
    for row in draw(links.collect(), n.div_ceil(2), seed).into_iter().chain(draw(numbers.collect(), n / 2, seed)) {
        out += &format!("| {} |\n", row.map(|c| c.replace('|', "/")).join(" | "));
    }
    out
}
