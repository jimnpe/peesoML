//! What a person needs to judge a fact: which of several namesakes is meant, a number written
//! the way it is said, and a warning when something was run by an operator that didn't exist yet.

use std::collections::{BTreeMap, HashMap};
use std::path::Path;

use crate::image::Graph;
use crate::keys_fetch::DATES_DIR;
use crate::solar_wikidata::read_rows;

/// "0.17767", "69.6 km", "11.5°": a plain number has no unit.
pub fn number(value: f64, unit: &str) -> String {
    let v = if value != 0.0 && !(1e-3..1e9).contains(&value.abs()) { format!("{value:.4e}") } else { format!("{}", (value * 1e5).round() / 1e5) };
    match unit {
        "" | "1" => v,
        "deg" => format!("{v}°"),
        u => format!("{v} {u}"),
    }
}

/// For every node whose name another node has too, a few words on which one it is: its kind and
/// where it is, then its position if that isn't enough. `None` for a name that is alone.
pub fn which(g: &Graph) -> Vec<Option<String>> {
    let name = |i: usize| g.labels[i].to_lowercase();
    let mut shared: HashMap<String, Vec<usize>> = HashMap::new();
    // A node for another name isn't a thing of its own.
    for i in (0..g.keys.len()).filter(|&i| !g.keys[i].starts_with("alias:")) {
        shared.entry(name(i)).or_default().push(i);
    }
    let mut about: HashMap<usize, [Vec<&str>; 2]> = HashMap::new();
    for (from, to, exact) in g.edges.keys() {
        let place = match exact.as_str() {
            "IsA" => 0,
            "OnBody" | "Orbits" => 1,
            _ => continue,
        };
        about.entry(*from).or_default()[place].push(&g.labels[*to]);
    }
    let mut at: HashMap<usize, BTreeMap<&str, f64>> = HashMap::new();
    for n in &g.numbers {
        at.entry(n.node).or_default().entry(&n.measure).or_insert(n.value);
    }
    let mut out = vec![None; g.keys.len()];
    for group in shared.values().filter(|v| v.len() > 1) {
        let words = |i: usize| {
            let [kinds, places] = about.get(&i).cloned().unwrap_or_default();
            [kinds.first().map(|k| k.to_string()), places.first().map(|p| format!("on or around {p}"))].into_iter().flatten().collect::<Vec<_>>().join(", ")
        };
        let said: Vec<String> = group.iter().map(|&i| words(i)).collect();
        for (&i, w) in group.iter().zip(&said) {
            let alone = !w.is_empty() && said.iter().filter(|x| *x == w).count() == 1;
            let spot = at.get(&i).and_then(|m| Some(format!("at {}, {}", number(*m.get("latitude")?, "deg"), number(*m.get("longitude")?, "deg"))));
            // The source's own ID is the last resort: it always tells them apart.
            let more = if alone { None } else { spot.or_else(|| g.keys[i].rsplit('/').next().map(str::to_string)) };
            out[i] = Some([Some(w.clone()).filter(|w| !w.is_empty()), more].into_iter().flatten().collect::<Vec<_>>().join(", "));
        }
    }
    out
}

/// Operators whose present form is younger than Wikidata says, each with its source.
const STARTS: &str = include_str!("../../../data/membrane/operator-starts.tsv");

/// The year an item began, the earliest its dates give, from the cached date answers; for the
/// operators in `operator-starts.tsv`, the year given there.
pub fn years(cache: &Path) -> HashMap<String, i64> {
    let mut out = HashMap::new();
    for r in read_rows(cache, DATES_DIR).unwrap_or_default().iter().filter(|r| r.len() == 3) {
        let (sign, digits) = r[2].strip_prefix('-').map_or((1, r[2].as_str()), |d| (-1, d));
        if let Some(y) = digits.split('-').next().and_then(|y| y.parse::<i64>().ok()) {
            let e = out.entry(r[0].clone()).or_insert(sign * y);
            *e = (*e).min(sign * y);
        }
    }
    for c in STARTS.lines().filter(|l| !l.starts_with('#')).map(|l| l.split('\t').collect::<Vec<_>>()) {
        if let Ok(y) = c[1].parse() {
            out.insert(c[0].to_string(), y);
        }
    }
    out
}

/// How many `OperatedBy` edges have a year on both sides, so they can be checked, and how many
/// there are.
pub fn checkable(g: &Graph, years: &HashMap<String, i64>) -> (usize, usize) {
    let dated = |i: usize| g.keys[i].rsplit('/').next().is_some_and(|q| years.contains_key(q));
    let all: Vec<_> = g.edges.keys().filter(|e| e.2 == "OperatedBy").collect();
    (all.iter().filter(|e| dated(e.0) && dated(e.1)).count(), all.len())
}

/// A warning for each `OperatedBy` edge whose operator began in a later year than the thing it
/// ran. The fact is kept: a successor may well be listed, and the warning says so.
pub fn too_early(g: &Graph, years: &HashMap<String, i64>) -> BTreeMap<(usize, usize, String), String> {
    let year = |i: usize| g.keys[i].rsplit('/').next().and_then(|q| years.get(q));
    let mut out = BTreeMap::new();
    for (from, to, exact) in g.edges.keys().filter(|e| e.2 == "OperatedBy") {
        if let (Some(thing), Some(operator)) = (year(*from), year(*to))
            && operator > thing
        {
            out.insert((*from, *to, exact.clone()), format!("{} began in {operator}, after {} in {thing}: a later form or successor, not the operator at the time", g.labels[*to], g.labels[*from]));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use storage_mmap::Relation;

    #[test]
    fn numbers_are_written_the_way_they_are_said() {
        assert_eq!(number(0.177673, "1"), "0.17767");
        assert_eq!(number(69.6, "km"), "69.6 km");
        assert_eq!(number(-19.9, "deg"), "-19.9°");
        assert_eq!(number(3.99252e8, "km"), "399252000 km");
        assert_eq!(number(1.9e27, "kg"), "1.9000e27 kg");
    }

    #[test]
    fn namesakes_are_told_apart_and_early_operators_flagged() {
        let mut g = Graph::default();
        let (a, b, c) = (g.node("x/Q1", "Kuiper"), g.node("x/Q2", "Kuiper"), g.node("x/Q3", "Tycho"));
        let (crater, mars, moon) = (g.node("x/Q4", "crater"), g.node("x/Q5", "Mars"), g.node("x/Q6", "Moon"));
        for (f, on) in [(a, mars), (b, moon), (c, moon)] {
            g.edge(f, crater, "IsA", Relation::IsA, "c".into());
            g.edge(f, on, "OnBody", Relation::AtLocation, "c".into());
        }
        let w = which(&g);
        assert_eq!(w[a].as_deref(), Some("crater, on or around Mars"));
        assert_eq!(w[c], None);
        let (p1, p2) = (g.node("x/Q7", "Paul Wild"), g.node("x/Q8", "Paul Wild"));
        assert_eq!((which(&g)[p1].as_deref(), which(&g)[p2].as_deref()), (Some("Q7"), Some("Q8")));

        let (flight, old, new) = (g.node("x/Q9", "Flight 9"), g.node("x/Q10", "Agency"), g.node("x/Q11", "Corporation"));
        g.edge(flight, old, "OperatedBy", Relation::RelatedTo, "c".into());
        g.edge(flight, new, "OperatedBy", Relation::RelatedTo, "c".into());
        let years = [("Q9", 2006), ("Q10", 1992), ("Q11", 2015)].map(|(q, y)| (q.to_string(), y)).into();
        let flags = too_early(&g, &years);
        assert_eq!(checkable(&g, &years), (2, 2));
        assert_eq!(super::years(Path::new("no cache"))["Q190795"], 2015, "Wikidata's 1992 is the older agency");
        assert_eq!(flags.len(), 1);
        assert!(flags.values().next().unwrap().starts_with("Corporation began in 2015, after Flight 9 in 2006"));
    }
}
