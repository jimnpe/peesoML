//! Choosing the cut-offs on a dev list (`data/answer_dev.tsv`), never on EVAL_QUESTIONS.md.
//! Each line is `kind<TAB>question<TAB>expected`, where `expected` is `|`-separated keywords
//! one of which a correct answer names, `yes`/`no` for "is X Y?", or `-` when the right answer
//! is "I don't know". Kinds: `graph` (a knowledge question), `remember` (a sentence to store
//! first), `recall` (a question about what was stored).
//!
//! Scoring: a plain right answer +1, a plain wrong answer -2 (a wrong answer is worse than not
//! knowing), a hedged answer +0.5 if right and -0.5 if wrong (half a claim), a right "I don't
//! know" +1. So a plain statement pays off above 75% precision, a hedge above 50%, and below
//! that "I don't know" is best. Ties go to the more careful cut-offs (higher plain, then higher
//! hedge, then a stricter seed match).

use std::fs;
use std::io;
use std::path::Path;

use crate::{Answerer, Config, Fact, Intent, Tier, classify, select};
use storage_mmap::Relation;

pub const PLAIN_GRID: [f32; 9] = [1.0, 1.5, 2.0, 2.5, 3.0, 4.0, 5.0, 6.0, 8.0];
pub const SEED_GRID: [f32; 4] = [0.25, 0.5, 0.75, 1.0];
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

/// Outcome counts for one setting.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Counts {
    pub right: usize,
    pub hedged_right: usize,
    pub wrong: usize,
    pub hedged_wrong: usize,
    pub dont_know: usize,
}

impl Counts {
    pub fn score(&self) -> f32 {
        self.right as f32 + 0.5 * self.hedged_right as f32 - 2.0 * self.wrong as f32 - 0.5 * self.hedged_wrong as f32
    }
}

/// What one reply did with one item: (right?, tier).
pub fn judge(intent: &Intent, facts: &[Fact], tier: Tier, expected: &[String]) -> Option<bool> {
    if tier == Tier::DontKnow {
        return if expected.is_empty() { Some(true) } else { None };
    }
    if expected.is_empty() {
        return Some(false);
    }
    if matches!(intent, Intent::IsProperty(..)) {
        let yes = facts.iter().any(|f| f.relation != Relation::Antonym);
        return Some(expected.iter().any(|e| (e == "yes") == yes));
    }
    let shown: Vec<String> = facts.iter().map(|f| format!("{} {}", f.answer(), f.text.as_deref().unwrap_or("")).to_lowercase()).collect();
    Some(shown.iter().any(|s| expected.iter().any(|k| s.contains(k.as_str()))))
}

fn tally(c: &mut Counts, tier: Tier, right: Option<bool>) {
    match (tier, right) {
        (_, None) => c.dont_know += 1,
        (Tier::Hedged, Some(true)) => c.hedged_right += 1,
        (Tier::Hedged, Some(false)) => c.hedged_wrong += 1,
        (_, Some(true)) => c.right += 1,
        (_, Some(false)) => c.wrong += 1,
    }
}

/// Every graph item's ranked candidates (computed once).
pub struct Prepared<'a> {
    pub items: Vec<(&'a DevItem, Intent, Vec<Fact>)>,
}

pub fn prepare<'a>(a: &Answerer, items: &'a [DevItem]) -> Prepared<'a> {
    let items = items
        .iter()
        .filter(|i| i.kind == "graph")
        .map(|i| {
            let intent = classify(&i.question);
            let facts = a.knowledge.candidates(&intent, &i.question);
            (i, intent, facts)
        })
        .collect();
    Prepared { items }
}

pub fn evaluate(p: &Prepared<'_>, cfg: &Config) -> Counts {
    let mut c = Counts::default();
    for (item, intent, facts) in &p.items {
        let (shown, tier) = select(facts, cfg);
        tally(&mut c, tier, judge(intent, &shown, tier, &item.expected));
    }
    c
}

/// Sweeps plain × hedge (hedge ≤ plain; equal means no hedged tier) × seed match.
pub fn sweep_tiers(p: &Prepared<'_>, base: Config) -> (Config, Vec<(Config, Counts)>) {
    let mut rows = Vec::new();
    for &plain in &PLAIN_GRID {
        for &hedge in PLAIN_GRID.iter().filter(|&&h| h <= plain) {
            for &seed_match in &SEED_GRID {
                let cfg = Config { plain, hedge, seed_match, ..base };
                rows.push((cfg, evaluate(p, &cfg)));
            }
        }
    }
    let key = |r: &(Config, Counts)| (r.1.score(), r.0.plain, r.0.hedge, r.0.seed_match);
    let best = rows.iter().copied().max_by(|a, b| key(a).partial_cmp(&key(b)).unwrap()).map_or(base, |r| r.0);
    (best, rows)
}

/// (threshold, correct, wrong, don't-know) per grid value.
pub type Row = (f32, usize, usize, usize);

fn best(rows: &[Row]) -> f32 {
    rows.iter()
        .fold((f32::MIN, i64::MIN), |b, r| {
            let s = r.1 as i64 - 2 * r.2 as i64;
            if s >= b.1 { (r.0, s) } else { b }
        })
        .0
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
                let hit = |s: &String| item.expected.iter().any(|k| s.to_lowercase().contains(k.as_str()));
                match (shown.is_empty(), item.expected.is_empty()) {
                    (true, true) => row.1 += 1,
                    (true, false) => row.3 += 1,
                    (false, true) => row.2 += 1,
                    (false, false) if shown.iter().any(hit) => row.1 += 1,
                    (false, false) => row.2 += 1,
                }
            }
            row
        })
        .collect();
    Ok((best(&rows), rows))
}
