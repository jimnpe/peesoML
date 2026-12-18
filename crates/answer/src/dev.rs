//! Choosing the honesty thresholds on a dev list (`data/answer_dev.tsv`), never on
//! EVAL_QUESTIONS.md. Each line is `kind<TAB>question<TAB>expected`, where `expected` is
//! `|`-separated keywords one of which a correct answer names, or `-` when the right answer is
//! "I don't know". Kinds: `graph` (a base-graph question), `remember` (a sentence to store
//! first), `recall` (a question about what was stored).
//!
//! Score of a threshold = correct answers − 2 × wrong answers (a wrong answer is worse than
//! not knowing); ties go to the higher, more careful threshold.

use std::fs;
use std::io;
use std::path::Path;

use crate::{Answerer, MAX_FACTS, classify};

pub const FACT_GRID: [f32; 8] = [1.0, 1.5, 2.0, 2.5, 3.0, 4.0, 5.0, 6.0];
pub const RECALL_GRID: [f32; 10] = [0.52, 0.54, 0.56, 0.58, 0.60, 0.62, 0.64, 0.66, 0.70, 0.75];

#[derive(Clone, Debug, PartialEq)]
pub struct DevItem {
    pub kind: String,
    pub question: String,
    pub expected: Vec<String>,
}

pub fn load(path: &Path) -> io::Result<Vec<DevItem>> {
    Ok(fs::read_to_string(path)?
        .lines()
        .filter(|l| !l.trim().is_empty() && !l.starts_with('#'))
        .filter_map(|l| {
            let mut c = l.split('\t');
            let (kind, question) = (c.next()?.trim().to_string(), c.next()?.trim().to_string());
            let expected = c.next().map_or(Vec::new(), |e| {
                if e.trim() == "-" { Vec::new() } else { e.split('|').map(|k| k.trim().to_lowercase()).collect() }
            });
            Some(DevItem { kind, question, expected })
        })
        .collect())
}

/// (threshold, correct, wrong, don't-know) per grid value.
pub type Row = (f32, usize, usize, usize);

fn judge(shown: &[String], expected: &[String]) -> (usize, usize, usize) {
    match (shown.is_empty(), expected.is_empty()) {
        (true, true) => (1, 0, 0),
        (true, false) => (0, 0, 1),
        (false, true) => (0, 1, 0),
        (false, false) => {
            let hit = shown.iter().any(|s| expected.iter().any(|k| s.to_lowercase().contains(k.as_str())));
            if hit { (1, 0, 0) } else { (0, 1, 0) }
        }
    }
}

fn best(rows: &[Row]) -> f32 {
    rows.iter()
        .fold((f32::MIN, i64::MIN), |b, r| {
            let s = r.1 as i64 - 2 * r.2 as i64;
            if s >= b.1 { (r.0, s) } else { b }
        })
        .0
}

/// Sweeps the fact threshold over the `graph` items.
pub fn sweep_facts(a: &Answerer, items: &[DevItem]) -> (f32, Vec<Row>) {
    let cands: Vec<(Vec<(f32, String)>, &DevItem)> = items
        .iter()
        .filter(|i| i.kind == "graph")
        .map(|i| {
            let facts = a.candidate_facts(&classify(&i.question));
            let named = facts.iter().map(|f| (f.weight, format!("{} {}", a.graph.name(f.to), a.graph.name(f.from)))).collect();
            (named, i)
        })
        .collect();
    let rows: Vec<Row> = FACT_GRID
        .iter()
        .map(|&t| {
            let mut row = (t, 0, 0, 0);
            for (facts, item) in &cands {
                let shown: Vec<String> = facts.iter().filter(|f| f.0 >= t).take(MAX_FACTS).map(|f| f.1.clone()).collect();
                let (c, w, d) = judge(&shown, &item.expected);
                (row.1, row.2, row.3) = (row.1 + c, row.2 + w, row.3 + d);
            }
            row
        })
        .collect();
    (best(&rows), rows)
}

/// Stores the `remember` items, then sweeps the recall threshold over the `recall` items.
pub fn sweep_recall(a: &mut Answerer, items: &[DevItem]) -> io::Result<(f32, Vec<Row>)> {
    for i in items.iter().filter(|i| i.kind == "remember") {
        a.personal.remember(&i.question)?;
    }
    let scored: Vec<(Option<(String, f32)>, &DevItem)> =
        items.iter().filter(|i| i.kind == "recall").map(|i| (a.personal.best(&i.question), i)).collect();
    let rows: Vec<Row> = RECALL_GRID
        .iter()
        .map(|&t| {
            let mut row = (t, 0, 0, 0);
            for (hit, item) in &scored {
                let shown: Vec<String> = hit.iter().filter(|h| h.1 >= t).map(|h| h.0.clone()).collect();
                let (c, w, d) = judge(&shown, &item.expected);
                (row.1, row.2, row.3) = (row.1 + c, row.2 + w, row.3 + d);
            }
            row
        })
        .collect();
    Ok((best(&rows), rows))
}
