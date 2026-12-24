//! Testing on held-out drives: predict "fails within the next 30 days" for every labelled
//! drive-day. Thresholds are chosen on dev drives (best F1); test drives are scored once.
//! Baselines: "never fails", and a single threshold on reallocated sectors (SMART 5).

use std::collections::BTreeMap;
use std::io;
use std::path::Path;

use crate::learn::{Labels, Learned};
use crate::slice::{self, Rec};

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

/// Drive-level outcome: failed drives caught (flagged at least once in their last 30 days)
/// or missed; drives flagged at least once, and how many of those failed in the slice
/// (flagged before the failure); days of warning (failure day − first flag) per failed
/// flagged drive.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Drives {
    pub caught: u64,
    pub missed: u64,
    pub flagged: u64,
    pub failed_flagged: u64,
    pub warning_days: Vec<i32>,
    pub drives: u64,
}

impl Drives {
    /// Failed drives flagged ÷ all drives flagged (`None` when none was flagged).
    pub fn precision(&self) -> Option<f64> {
        (self.flagged > 0).then_some(self.failed_flagged as f64 / self.flagged as f64)
    }

    pub fn median_warning(&self) -> Option<f64> {
        let mut w = self.warning_days.clone();
        w.sort_unstable();
        let n = w.len();
        (n > 0).then(|| if n % 2 == 1 { f64::from(w[n / 2]) } else { f64::from(w[n / 2 - 1] + w[n / 2]) / 2.0 })
    }
}

/// Day-level confusion of each rule on the records `keep` selects, plus drive-level outcomes.
pub fn score(base: &Path, labels: &Labels, l: &Learned, keep: impl Fn(&Rec) -> bool, rules: &[Rule]) -> io::Result<(Vec<Confusion>, Vec<Drives>)> {
    let mut c = vec![Confusion::default(); rules.len()];
    // Per drive and rule: (has positive days, caught, first flag day).
    let mut per: BTreeMap<u32, Vec<(bool, bool, Option<i32>)>> = BTreeMap::new();
    slice::each(base, |r| {
        if !keep(r) {
            return;
        }
        let Some(pos) = labels.label(r) else { return };
        let d = per.entry(r.drive).or_insert_with(|| vec![(false, false, None); rules.len()]);
        let s = l.score(r);
        for (i, rule) in rules.iter().enumerate() {
            let f = rule.flags(s, r);
            c[i].add(f, pos);
            d[i].0 |= pos;
            d[i].1 |= f && pos;
            if f {
                d[i].2 = Some(d[i].2.map_or(r.day, |x| x.min(r.day)));
            }
        }
    })?;
    let mut drives = vec![Drives::default(); rules.len()];
    for (drive, d) in &per {
        let fail = labels.fail_day[*drive as usize];
        for (i, &(pos, caught, first)) in d.iter().enumerate() {
            let o = &mut drives[i];
            o.drives += 1;
            o.caught += u64::from(pos && caught);
            o.missed += u64::from(pos && !caught);
            if let Some(f0) = first {
                o.flagged += 1;
                if let Some(fd) = fail.filter(|&fd| fd >= f0) {
                    o.failed_flagged += 1;
                    o.warning_days.push(fd - f0);
                }
            }
        }
    }
    Ok((c, drives))
}

/// The candidate with the best F1 on the records `keep` selects (dev drives); ties go to the
/// stricter threshold, listed later.
pub fn choose(base: &Path, labels: &Labels, l: &Learned, keep: impl Fn(&Rec) -> bool, candidates: &[Rule]) -> io::Result<(Rule, Confusion)> {
    let (c, _) = score(base, labels, l, keep, candidates)?;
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

pub fn realloc_candidates() -> Vec<Rule> {
    REALLOC.iter().map(|&t| Rule::Realloc(t)).collect()
}
