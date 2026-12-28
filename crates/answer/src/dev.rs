//! Choosing the cut-offs on a dev list (`data/answer_dev.tsv`), never on EVAL_QUESTIONS.md.
//! Each line is `kind<TAB>question<TAB>expected`, where `expected` is `|`-separated keywords
//! one of which a correct answer names, `yes`/`no` for "is X Y?", or `-` when the right answer
//! is "I don't know". Kinds: `graph` (a knowledge question), `remember` (a sentence to store
//! first), `recall` (a question about what was stored).
//!
//! Scoring: a reply whose every shown fact names an expected keyword is right (+1); one that
//! shows a right fact next to a wrong one is mixed (0: it is not wrong, but it claims too
//! much); one with no right fact is wrong (-2: a wrong answer is worse than not knowing); a
//! right "I don't know" is +1. Ties go to the more careful setting (higher confidence cut-off,
//! then higher ratio, then a stricter seed match).

use fs_err as fs;
use std::io;
use std::path::Path;

use crate::{Answerer, Config, Fact, Intent, Tier, choose, classify};
use storage_mmap::Relation;

pub const PLAIN_GRID: [f32; 9] = [1.0, 1.5, 2.0, 2.5, 3.0, 4.0, 5.0, 6.0, 8.0];
pub const RATIO_GRID: [f32; 8] = [0.0, 0.1, 0.2, 0.3, 0.5, 0.7, 0.9, 1.0];
pub const SEED_GRID: [f32; 4] = [0.25, 0.5, 0.75, 1.0];
pub const RECALL_GRID: [f32; 7] = [0.25, 0.34, 0.5, 0.6, 0.67, 0.75, 1.0];

#[derive(Clone, Debug, PartialEq)]
pub struct DevItem {
    pub kind: String,
    pub question: String,
    pub expected: Vec<String>,
}

pub fn load(path: &Path) -> io::Result<Vec<DevItem>> {
    Ok(fs::read_to_string(path)?
        .lines()
        .filter(|l| !l.trim().is_empty() && !l.starts_with('#') && !unlabelled(l))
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

/// A drawn line whose expected answer is still `?`.
fn unlabelled(line: &str) -> bool {
    line.split('\t').nth(2).is_some_and(|e| e.trim() == "?")
}

/// How many drawn lines still wait for a label.
pub fn waiting(path: &Path) -> io::Result<usize> {
    Ok(fs::read_to_string(path)?.lines().filter(|l| !l.starts_with('#') && unlabelled(l)).count())
}

/// Outcome counts for one setting.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Counts {
    pub right: usize,
    pub mixed: usize,
    pub wrong: usize,
    pub dont_know: usize,
}

impl Counts {
    pub fn score(&self) -> f32 {
        self.right as f32 - 2.0 * self.wrong as f32
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    Right,
    Mixed,
    Wrong,
    DontKnow,
}

impl Verdict {
    pub fn name(self) -> &'static str {
        match self {
            Verdict::Right => "right",
            Verdict::Mixed => "mixed",
            Verdict::Wrong => "wrong",
            Verdict::DontKnow => "don't know",
        }
    }
}

/// What one reply did with one item.
pub fn judge(intent: &Intent, facts: &[Fact], tier: Tier, expected: &[String]) -> Verdict {
    if tier == Tier::DontKnow {
        return if expected.is_empty() { Verdict::Right } else { Verdict::DontKnow };
    }
    if expected.is_empty() {
        return Verdict::Wrong;
    }
    if matches!(intent, Intent::IsProperty(..)) {
        let yes = facts.iter().any(|f| f.relation != Relation::Antonym);
        return if expected.iter().any(|e| (e == "yes") == yes) { Verdict::Right } else { Verdict::Wrong };
    }
    let hits = facts
        .iter()
        .filter(|f| {
            // The subject's own name in an explanation is not an answer.
            let subject = if f.incoming { &f.to } else { &f.from };
            let text = f.text.as_deref().unwrap_or("").to_lowercase().replace(&subject.to_lowercase(), "");
            let shown = format!("{} {text}", f.answer().to_lowercase());
            expected.iter().any(|k| shown.contains(k.as_str()))
        })
        .count();
    match hits {
        0 => Verdict::Wrong,
        n if n == facts.len() => Verdict::Right,
        _ => Verdict::Mixed,
    }
}

pub fn tally(c: &mut Counts, v: Verdict) {
    match v {
        Verdict::Right => c.right += 1,
        Verdict::Mixed => c.mixed += 1,
        Verdict::Wrong => c.wrong += 1,
        Verdict::DontKnow => c.dont_know += 1,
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
            let facts = a.candidates(&intent, &i.question);
            (i, intent, facts)
        })
        .collect();
    Prepared { items }
}

pub fn evaluate(p: &Prepared<'_>, cfg: &Config) -> Counts {
    let mut c = Counts::default();
    for (item, intent, facts) in &p.items {
        let (shown, tier) = choose(intent, facts, cfg);
        tally(&mut c, judge(intent, &shown, tier, &item.expected));
    }
    c
}

/// Sweeps the confidence cut-off × the relative ratio × seed match.
pub fn sweep(p: &Prepared<'_>, base: Config) -> (Config, Vec<(Config, Counts)>) {
    let mut rows = Vec::new();
    for &plain in &PLAIN_GRID {
        for &ratio in &RATIO_GRID {
            for &seed_match in &SEED_GRID {
                let cfg = Config { plain, ratio, seed_match, ..base };
                rows.push((cfg, evaluate(p, &cfg)));
            }
        }
    }
    let key = |r: &(Config, Counts)| (r.1.score(), r.0.plain, r.0.ratio, r.0.seed_match);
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
    let scored: Vec<(Option<(String, f32)>, &DevItem)> = items
        .iter()
        .filter(|i| i.kind == "recall")
        .map(|i| (a.personal.best(&i.question).map(|(r, s)| (r.sentence.clone(), s)), i))
        .collect();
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

/// The strong-fact cut-off (`Config::strong`) from the dev list: every single-source
/// HasProperty fact shown at `cfg` is judged on its own against the expected keywords; the
/// cut-off is the lowest shown weight at and above which every such fact is right, so a
/// plain "is" is never said of a fact the dev list marks wrong, and that has at least
/// [`MIN_STRONG_EVIDENCE`] judged facts at or above it (infinite otherwise: then only facts
/// with two or more sources are said plainly). Returns it with the facts judged (question, answer, weight, verdict).
/// Judged facts a strong-fact cut-off needs at or above it (fixed before looking at them).
pub const MIN_STRONG_EVIDENCE: usize = 10;

pub fn strong_cutoff(p: &Prepared, cfg: &Config) -> (f32, Vec<(String, String, f32, Verdict)>) {
    let mut seen = Vec::new();
    for (item, intent, facts) in &p.items {
        let (shown, tier) = crate::choose(intent, facts, cfg);
        for f in shown.iter().filter(|f| f.relation == Relation::HasProperty && f.sources < 2) {
            let v = judge(intent, std::slice::from_ref(f), tier, &item.expected);
            seen.push((item.question.clone(), f.answer().to_string(), f.weight, v));
        }
    }
    seen.sort_by(|a, b| b.2.total_cmp(&a.2));
    let mut cut = f32::INFINITY;
    for (i, s) in seen.iter().enumerate() {
        // All facts at this weight or above must be right.
        if i + 1 >= MIN_STRONG_EVIDENCE && seen[..=i].iter().all(|x| x.3 == Verdict::Right) && seen.get(i + 1).is_none_or(|n| n.2 < s.2) {
            cut = s.2;
        } else if s.3 != Verdict::Right {
            break;
        }
    }
    (cut, seen)
}
