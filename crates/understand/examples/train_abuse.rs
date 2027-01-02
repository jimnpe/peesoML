//! Learns the weights of the second abuse reader (logistic regression) and writes
//! `data/crisis/abuse-weights.tsv`. Run from the repository root:
//! `cargo run --release -p understand --example train_abuse`.

use std::collections::HashMap;
use std::fs;

use understand::abuse::{features, share, tokens};

/// Ordinary wordings the repository already holds: (file, column).
const ORDINARY: [(&str, usize); 5] = [
    ("data/understand/phrasings.tsv", 1),
    ("data/understand/smalltalk.tsv", 1),
    ("data/understand/followups.tsv", 0),
    ("data/crisis/wordings.tsv", 1),
    ("data/crisis/abuse-ordinary.tsv", 1),
];
/// Lines of real conversations count for more, by their source: most messages are of their
/// kind, and those typed to an assistant most of all. Set on practice messages.
const COUNTS: [(&str, f32); 2] = [("oasst", 10.0), ("taskmaster", 3.0)];
const ROUNDS: usize = 200;
const RATE: f32 = 0.3;
/// How strongly weights are held near zero, over the whole set.
const SHRINK: f32 = 0.1;
/// The heaviest this many are kept.
const KEEP: usize = 50_000;

struct Line {
    disclosure: f32,
    counts: f32,
    signs: Vec<usize>,
}

fn main() -> std::io::Result<()> {
    let rows = |file: &str| fs::read_to_string(file).map(|t| t.lines().filter(|l| !l.starts_with('#') && !l.is_empty()).map(str::to_string).collect::<Vec<_>>());
    let mut ids: HashMap<String, usize> = HashMap::new();
    let mut signs = |text: &str| -> Vec<usize> {
        features(&tokens(text))
            .into_iter()
            .map(|f| {
                let next = ids.len();
                *ids.entry(f).or_insert(next)
            })
            .collect()
    };
    let mut lines: Vec<Line> = Vec::new();
    for row in rows("data/crisis/abuse-train.tsv")? {
        let (label, text) = row.split_once('\t').expect("label and line");
        lines.push(Line { disclosure: if label == "1" { 1.0 } else { 0.0 }, counts: 1.0, signs: signs(text) });
    }
    for (file, column) in ORDINARY {
        for row in rows(file)? {
            let Some(text) = row.split('\t').nth(column) else { continue };
            let counts = COUNTS.iter().find(|c| row.starts_with(c.0)).map_or(1.0, |c| c.1);
            lines.push(Line { disclosure: 0.0, counts, signs: signs(text) });
        }
    }
    let mut weight = vec![0.0f32; ids.len()];
    // Each weight's own step shrinks as it is moved (Adagrad).
    let mut moved = vec![1e-6f32; ids.len()];
    let (mut bias, mut bias_moved) = (0.0f32, 1e-6f32);
    // Lines a sign is in, so that holding it back is spread over them.
    let mut seen = vec![0.0f32; ids.len()];
    lines.iter().flat_map(|l| &l.signs).for_each(|&f| seen[f] += 1.0);
    for round in 0..ROUNDS {
        // The same order every time: a stride that visits every line once.
        for n in 0..lines.len() {
            let l = &lines[(n * 7919 + round) % lines.len()];
            let share = share(l.signs.len());
            let z = bias + l.signs.iter().map(|&f| weight[f]).sum::<f32>() * share;
            let wrong = l.counts * (1.0 / (1.0 + (-z).exp()) - l.disclosure);
            bias_moved += wrong * wrong;
            bias -= RATE * wrong / bias_moved.sqrt();
            for &f in &l.signs {
                let g = wrong * share + SHRINK * weight[f] / seen[f];
                moved[f] += g * g;
                weight[f] -= RATE * g / moved[f].sqrt();
            }
        }
    }
    let mut kept: Vec<(&str, f32)> = ids.iter().map(|(f, &i)| (f.as_str(), weight[i])).collect();
    kept.sort_by(|a, b| b.1.abs().total_cmp(&a.1.abs()).then(a.0.cmp(b.0)));
    kept.truncate(KEEP);
    kept.sort_by_key(|k| k.0);
    let mut out = format!("# Learned by `cargo run --release -p understand --example train_abuse`; do not edit by hand.\n(bias)\t{bias:.2}\n");
    for (f, v) in &kept {
        out.push_str(&format!("{f}\t{v:.2}\n"));
    }
    println!("{} lines, {} signs, {} kept", lines.len(), ids.len(), kept.len());
    fs::write("data/crisis/abuse-weights.tsv", out)
}
