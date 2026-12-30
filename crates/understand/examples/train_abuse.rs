//! Learns the weights of the second abuse reader (logistic regression) and writes
//! `data/crisis/abuse-weights.tsv`. Run from the repository root:
//! `cargo run --release -p understand --example train_abuse`.

use std::collections::{BTreeMap, HashMap};
use std::fs;

use understand::abuse::{features, tokens};

/// Ordinary wordings the repository already holds: (file, column).
const ORDINARY: [(&str, usize); 4] = [("data/understand/phrasings.tsv", 1), ("data/understand/smalltalk.tsv", 1), ("data/understand/followups.tsv", 0), ("data/crisis/wordings.tsv", 1)];
const ROUNDS: usize = 300;
const RATE: f32 = 0.2;
const SHRINK: f32 = 0.002;
/// A weight nearer zero than this is left out.
const KEEP: f32 = 0.05;

fn main() -> std::io::Result<()> {
    let rows = |file: &str| fs::read_to_string(file).map(|t| t.lines().filter(|l| !l.starts_with('#') && !l.is_empty()).map(str::to_string).collect::<Vec<_>>());
    let mut lines: Vec<(f32, Vec<String>)> = Vec::new();
    for row in rows("data/crisis/abuse-train.tsv")? {
        let (label, text) = row.split_once('\t').expect("label and line");
        lines.push((if label == "1" { 1.0 } else { 0.0 }, features(&tokens(text))));
    }
    for (file, column) in ORDINARY {
        lines.extend(rows(file)?.iter().filter_map(|r| r.split('\t').nth(column)).map(|t| (0.0, features(&tokens(t)))));
    }
    let ones = lines.iter().filter(|l| l.0 > 0.5).count() as f32;
    // Both sides weigh the same, however many lines each has.
    let weight = |y: f32| 0.5 * lines.len() as f32 / if y > 0.5 { ones } else { lines.len() as f32 - ones };
    let mut table: HashMap<&str, f32> = HashMap::new();
    let mut bias = 0.0f32;
    for round in 0..ROUNDS {
        let rate = RATE / (1.0 + round as f32 / 50.0);
        // The same order every time: a stride that visits every line once.
        for n in 0..lines.len() {
            let (y, f) = &lines[(n * 7919 + round) % lines.len()];
            let scale = 4.0 / (f.len() as f32).sqrt().max(1.0);
            let z = bias + f.iter().filter_map(|f| table.get(f.as_str())).sum::<f32>() * scale;
            let step = rate * weight(*y) * (y - 1.0 / (1.0 + (-z).exp()));
            bias += step * 0.2;
            for f in f {
                let v = table.entry(f.as_str()).or_insert(0.0);
                *v += step * scale * 0.25 - rate * SHRINK * *v;
            }
        }
    }
    let kept: BTreeMap<&str, f32> = table.into_iter().filter(|(_, v)| v.abs() >= KEEP).collect();
    let mut out = format!("# Learned by `cargo run -p understand --example train_abuse`; do not edit by hand.\n(bias)\t{bias:.3}\n");
    for (f, v) in &kept {
        out.push_str(&format!("{f}\t{v:.3}\n"));
    }
    println!("{} lines, {} weights", lines.len(), kept.len());
    fs::write("data/crisis/abuse-weights.tsv", out)
}
