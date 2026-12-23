//! `peeso-cli conflicts`: finds the facts in the knowledge images that contradict each other,
//! weighs their evidence and writes the list answers use (`<first image>.conflicts`).

use std::collections::BTreeMap;
use std::io::{self, BufRead};
use std::path::{Path, PathBuf};

use answer::conflict::{Conflict, HEADER, NEGATIVE, Negatives, Side, detect, path_of};
use answer::graph::Graph;

use peeso_cli::conceptnet::{self, provenance::json_strings};

pub const USAGE: &str = "  peeso-cli conflicts --concepts conceptnet.hdc [--wikidata <img>] [--pack <img>] [--online <img>] [--input conceptnet-assertions-5.7.0.csv.gz: its negative facts] [--out <file>]   (facts that contradict each other -> <image>.conflicts)";

/// ConceptNet's negative facts, which the image leaves out.
fn negatives(input: &Path) -> io::Result<Negatives> {
    let mut found: BTreeMap<_, (Vec<String>, f32, Vec<String>)> = BTreeMap::new();
    for line in conceptnet::open_reader(input)?.lines() {
        let line = line?;
        let c: Vec<&str> = line.splitn(5, '\t').collect();
        let [_, rel, from, to, json] = c[..] else { continue };
        let Some(&(name, denied)) = NEGATIVE.iter().find(|n| rel.strip_prefix("/r/") == Some(n.0)) else { continue };
        let (Some(from), Some(to)) = (conceptnet::concept_term(from, "en"), conceptnet::concept_term(to, "en")) else { continue };
        let (from, to) = (conceptnet::normalize_phrase(from), conceptnet::normalize_phrase(to));
        let row = found.entry((from, denied.name(), to)).or_insert_with(|| (Vec::new(), 0.0, vec![name.to_string()]));
        row.0.extend(json_strings(json, "contributor").into_iter().map(str::to_string));
        row.1 = row.1.max(conceptnet::json_number(json, "weight").unwrap_or(1.0));
    }
    let side = |(from, denied, to): (String, &str, String), (mut who, weight, name): (Vec<String>, f32, Vec<String>)| {
        who.sort();
        who.dedup();
        let relation = storage_mmap::Relation::from_name(denied).expect("a relation of NEGATIVE");
        let side = Side { from: from.clone(), relation: name.concat(), to: to.clone(), sources: who.len().max(1) as u32, weight, credits: "ConceptNet 5.7 (Open Mind Common Sense; CC BY 4.0)".into() };
        ((from, relation, to), side)
    };
    Ok(found.into_iter().map(|(k, v)| side(k, v)).collect())
}

pub fn run(args: &[String]) -> io::Result<()> {
    let all = |flag: &str| args.windows(2).filter(|a| a[0] == flag).map(|a| PathBuf::from(&a[1])).collect::<Vec<_>>();
    let images = all("--concepts");
    let Some(first) = images.first() else { return Err(io::Error::new(io::ErrorKind::InvalidInput, format!("usage:\n{USAGE}"))) };
    let graphs = images.iter().chain(&all("--wikidata")).chain(&all("--pack")).chain(&all("--online")).map(|p| Graph::open(p)).collect::<io::Result<Vec<_>>>()?;
    let negatives = all("--input").first().map(|p| negatives(p)).transpose()?.unwrap_or_default();
    let found = detect(&graphs.iter().collect::<Vec<_>>(), &negatives);
    let out = all("--out").into_iter().next().unwrap_or_else(|| path_of(first));
    let text: Vec<String> = found.iter().map(Conflict::row).collect();
    std::fs::write(&out, format!("{HEADER}\n{}\n", text.join("\n")))?;
    let mut count: BTreeMap<&str, (usize, usize)> = BTreeMap::new();
    for c in &found {
        let n = count.entry(c.kind.name()).or_default();
        n.0 += 1;
        n.1 += usize::from(c.split);
    }
    println!("{} conflicts, {} negative facts read -> {}\n\nkind | found | split\n---|---|---", found.len(), negatives.len(), out.display());
    count.iter().for_each(|(k, (n, s))| println!("{k} | {n} | {s}"));
    Ok(())
}
