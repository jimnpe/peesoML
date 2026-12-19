//! Testing on held-out drives: predict "fails within the next 30 days" for every labelled
//! drive-day. Thresholds are chosen on dev drives (best F1); test drives are scored once.
//! Baselines: "never fails", and a single threshold on reallocated sectors (SMART 5).

use std::collections::BTreeMap;
use std::io;
use std::path::Path;

use crate::learn::{Labels, Learned};
use crate::slice::{self, Rec};
use crate::Part;

/// Reallocated-sector thresholds tried for the baseline ("flag when SMART 5 raw ≥ T").
pub const REALLOC: [u32; 12] = [1, 2, 4, 8, 16, 32, 64, 128, 256, 512, 1024, 2048];

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Confusion {
    pub tp: u64,
    pub fp: u64,
    pub fn_: u64,
    pub tn: u64,
}

impl Confusion {
    pub fn add(&mut self, flagged: bool, pos: bool) {
        match (flagged, pos) {
            (true, true) => self.tp += 1,
            (true, false) => self.fp += 1,
            (false, true) => self.fn_ += 1,
            (false, false) => self.tn += 1,
        }
    }

    /// `None` when nothing was flagged.
    pub fn precision(&self) -> Option<f64> {
        (self.tp + self.fp > 0).then(|| self.tp as f64 / (self.tp + self.fp) as f64)
    }

    pub fn recall(&self) -> f64 {
        self.tp as f64 / (self.tp + self.fn_).max(1) as f64
    }

    pub fn f1(&self) -> f64 {
        let p = self.precision().unwrap_or(0.0);
        let r = self.recall();
        if p + r == 0.0 { 0.0 } else { 2.0 * p * r / (p + r) }
    }
}

/// A rule that flags a drive-day.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Rule {
    Never,
    /// Learned facts: the highest kept rate among the day's readings ≥ this.
    Learned(f64),
    /// Reallocated sectors (SMART 5 raw) ≥ this.
    Realloc(u32),
}

impl Rule {
    /// `score` is the day's learned score ([`Learned::score`]), computed once per day.
    pub fn flags(&self, score: f64, r: &Rec) -> bool {
        match *self {
            Rule::Never => false,
            Rule::Learned(t) => score >= t && t > 0.0,
            Rule::Realloc(t) => r.readings[0].is_some_and(|v| v >= t),
        }
    }
}

/// Drive-level outcome on test drives: failed drives caught (flagged at least once in their
/// last 30 days), failed drives missed, and drives flagged on a day not followed by failure.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Drives {
    pub caught: u64,
    pub missed: u64,
    pub false_alarm_drives: u64,
    pub drives: u64,
}

/// Day-level confusion of each rule on one part, plus drive-level outcomes.
pub fn score(base: &Path, labels: &Labels, l: &Learned, which: Part, rules: &[Rule]) -> io::Result<(Vec<Confusion>, Vec<Drives>)> {
    let mut c = vec![Confusion::default(); rules.len()];
    // Per drive and rule: (has positive days, caught, false alarm).
    let mut per: BTreeMap<u32, Vec<(bool, bool, bool)>> = BTreeMap::new();
    slice::each(base, |r| {
        if labels.parts[r.drive as usize] != which {
            return;
        }
        let Some(pos) = labels.label(r) else { return };
        let d = per.entry(r.drive).or_insert_with(|| vec![(false, false, false); rules.len()]);
        let s = l.score(r);
        for (i, rule) in rules.iter().enumerate() {
            let f = rule.flags(s, r);
            c[i].add(f, pos);
            d[i].0 |= pos;
            d[i].1 |= f && pos;
            d[i].2 |= f && !pos;
        }
    })?;
    let mut drives = vec![Drives::default(); rules.len()];
    for d in per.values() {
        for (i, &(pos, caught, fa)) in d.iter().enumerate() {
            drives[i].drives += 1;
            drives[i].caught += u64::from(pos && caught);
            drives[i].missed += u64::from(pos && !caught);
            drives[i].false_alarm_drives += u64::from(fa);
        }
    }
    Ok((c, drives))
}

/// The candidate with the best dev F1 (ties go to the stricter threshold, listed later).
pub fn choose(base: &Path, labels: &Labels, l: &Learned, candidates: &[Rule]) -> io::Result<(Rule, Confusion)> {
    let (c, _) = score(base, labels, l, Part::Dev, candidates)?;
    let best = (0..candidates.len()).fold(0, |b, i| if c[i].f1() >= c[b].f1() { i } else { b });
    Ok((candidates[best], c[best]))
}

/// Learned-rule thresholds: every distinct kept rate.
pub fn learned_candidates(l: &Learned) -> Vec<Rule> {
    let mut rates: Vec<f64> = l.kept.values().copied().collect();
    rates.sort_by(f64::total_cmp);
    rates.dedup();
    rates.into_iter().map(Rule::Learned).collect()
}
