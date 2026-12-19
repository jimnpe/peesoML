//! The whole held-out run: labels, counting on train drives, thresholds on dev drives, one
//! scoring of test drives, the image, and a Markdown report.

use std::fmt::Write as _;
use std::io;
use std::path::Path;

use crate::eval::{self, Confusion, Drives, REALLOC, Rule};
use crate::learn::{self, Labels, MIN_DAYS, MIN_DRIVES, MIN_LIFT};
use crate::{HORIZON, Part, image, slice};

fn pct(x: Option<f64>) -> String {
    x.map_or("n/a (nothing flagged)".into(), |v| format!("{:.1}%", 100.0 * v))
}

fn row(name: &str, c: &Confusion, d: &Drives) -> String {
    format!(
        "| {name} | {} | {:.1}% | {:.3} | {} | {} | {} | {} of {} | {} |\n",
        pct(c.precision()), 100.0 * c.recall(), c.f1(), c.tp, c.fp, c.fn_, d.caught, d.caught + d.missed, d.false_alarm_drives
    )
}

fn rule_name(r: &Rule) -> String {
    match r {
        Rule::Never => "never fails".into(),
        Rule::Learned(t) => format!("learned facts, rate >= {:.1}%", 100.0 * t),
        Rule::Realloc(t) => format!("reallocated sectors (SMART 5) >= {t}"),
    }
}

pub fn run(base: &Path, image_out: &Path, dataset: &str) -> io::Result<String> {
    let (serials, models) = slice::drives(base)?;
    let labels = Labels::open(base)?;
    let l = learn::learn(base, &labels, models.len())?;
    let kept = image::write(&l, &models, dataset, image_out)?;
    let (learned, lc) = eval::choose(base, &labels, &l, &eval::learned_candidates(&l))?;
    let realloc: Vec<Rule> = REALLOC.iter().map(|&t| Rule::Realloc(t)).collect();
    let (ra, rc) = eval::choose(base, &labels, &l, &realloc)?;
    let rules = [Rule::Never, Rule::Realloc(1), ra, learned];
    let (test, drives) = eval::score(base, &labels, &l, Part::Test, &rules)?;
    let (dev, dev_drives) = eval::score(base, &labels, &l, Part::Dev, &rules)?;

    let count = |p: Part| labels.parts.iter().filter(|&&x| x == p).count();
    let failed = |p: Part| labels.parts.iter().zip(&labels.fail_day).filter(|(x, f)| **x == p && f.is_some()).count();
    let mut s = String::new();
    writeln!(s, "## Data\n").ok();
    writeln!(s, "- Slice: {dataset}. Models: {}.", models.join(", ")).ok();
    writeln!(s, "- Drives: {} ({} failed in the slice). Split by a fixed hash of the serial: train {} ({} failed), dev {} ({} failed), test {} ({} failed).", serials.len(), labels.fail_day.iter().filter(|f| f.is_some()).count(), count(Part::Train), failed(Part::Train), count(Part::Dev), failed(Part::Dev), count(Part::Test), failed(Part::Test)).ok();
    writeln!(s, "- A drive-day is positive when the drive failed within the next {HORIZON} days. Days in the last {HORIZON} days of the slice are left out (their future is unknown).").ok();
    writeln!(s, "- Test: {} drive-days, {} positive ({:.3}%).\n", test[0].tp + test[0].fp + test[0].fn_ + test[0].tn, test[0].fn_, 100.0 * test[0].fn_ as f64 / (test[0].fn_ + test[0].tn).max(1) as f64).ok();
    writeln!(s, "## Learned facts\n").ok();
    writeln!(s, "{} conditions counted on train drives; {kept} kept as \"observed\" facts (non-zero range, >= {MIN_DRIVES} drives, >= {MIN_DAYS} drive-days, >= {MIN_LIFT}x the model's base rate; rules fixed before any result).\n", l.counts.len()).ok();
    writeln!(s, "| fact (observed) | drive-days | within {HORIZON} d of failure | rate | drives | failed drives | lift |\n|---|---|---|---|---|---|---|").ok();
    let mut kept_list: Vec<_> = l.kept.iter().collect();
    kept_list.sort_by(|a, b| b.1.total_cmp(a.1));
    for (c, _) in kept_list {
        let n = &l.counts[c];
        writeln!(s, "| {} | {} | {} | {:.1}% | {} | {} | {:.1}x |", learn::name(c, &models), n.days, n.pos_days, 100.0 * n.rate(), n.drives, n.pos_drives, l.lift(c)).ok();
    }
    writeln!(s, "\nBase rates (train): {}.\n", (0..models.len()).map(|m| format!("{} {:.3}%", models[m], 100.0 * l.base_rate(m as u16))).collect::<Vec<_>>().join(", ")).ok();
    writeln!(s, "## Held-out results\n\nThresholds chosen on dev drives by F1: learned rule {} (dev F1 {:.3}), reallocated sectors {} (dev F1 {:.3}). Test drives scored once.\n", rule_name(&learned), lc.f1(), rule_name(&ra), rc.f1()).ok();
    let head = "| rule | precision | recall | F1 | TP | FP | FN | failed drives caught | drives with a false alarm |\n|---|---|---|---|---|---|---|---|---|\n";
    writeln!(s, "### Test drives (drive-days)\n\n{head}{}", rules.iter().zip(&test).zip(&drives).map(|((r, c), d)| row(&rule_name(r), c, d)).collect::<String>()).ok();
    writeln!(s, "### Dev drives (where thresholds were chosen)\n\n{head}{}", rules.iter().zip(&dev).zip(&dev_drives).map(|((r, c), d)| row(&rule_name(r), c, d)).collect::<String>()).ok();
    Ok(s)
}
