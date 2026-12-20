//! The whole held-out run: labels, counting on train drives, thresholds on dev drives, one
//! scoring of test drives, leave-one-model-out transfer, the image, and a Markdown report.

use std::fmt::Write as _;
use std::io;
use std::path::Path;

use crate::eval::{self, Confusion, Drives, Rule};
use crate::image::{self, FactSet};
use crate::learn::{self, Labels, Learned, MIN_DAYS, MIN_DRIVES, MIN_LIFT, SAME_RANGE, Spec};
use crate::slice::{self, Rec};
use crate::{HORIZON, Part};

/// Pooled facts serve unknown models only if they beat the dev-chosen reallocated-sectors
/// threshold (test F1) on at least this many held-out models (fixed before the run).
pub const TRANSFER_MODELS: usize = 3;

fn pct(x: Option<f64>) -> String {
    x.map_or("n/a".into(), |v| format!("{:.1}%", 100.0 * v))
}

const HEAD: &str = "| rule | precision | recall | F1 | TP | FP | FN | failed drives caught (last 30 d) | drives flagged | drive precision | median days of warning |\n|---|---|---|---|---|---|---|---|---|---|---|\n";

fn row(name: &str, c: &Confusion, d: &Drives) -> String {
    format!(
        "| {name} | {} | {:.1}% | {:.3} | {} | {} | {} | {} of {} | {} | {} | {} |\n",
        pct(c.precision()), 100.0 * c.recall(), c.f1(), c.tp, c.fp, c.fn_, d.caught, d.caught + d.missed, d.flagged, pct(d.precision()),
        d.median_warning().map_or("n/a".into(), |w| format!("{w:.0}"))
    )
}

fn rule_name(r: &Rule, what: &str) -> String {
    match r {
        Rule::Never => "never fails".into(),
        Rule::Learned(t) => format!("{what}, rate >= {:.1}%", 100.0 * t),
        Rule::Realloc(t) => format!("reallocated sectors (SMART 5) >= {t}"),
    }
}

struct Ctx<'a> {
    base: &'a Path,
    labels: &'a Labels,
}

impl Ctx<'_> {
    fn sel(&self, part: Part, model: impl Fn(u16) -> bool) -> impl Fn(&Rec) -> bool {
        let parts = &self.labels.parts;
        move |r: &Rec| parts[r.drive as usize] == part && model(r.model)
    }

    fn scores(&self, l: &Learned, keep: impl Fn(&Rec) -> bool, rules: &[Rule]) -> io::Result<(Vec<Confusion>, Vec<Drives>)> {
        eval::score(self.base, self.labels, l, keep, rules)
    }
}

pub fn run(base: &Path, image_out: &Path, dataset: &str) -> io::Result<String> {
    let (serials, models) = slice::drives(base)?;
    let labels = Labels::open(base)?;
    let cx = Ctx { base, labels: &labels };
    let all = vec![true; models.len()];
    let spec = |train_models: Vec<bool>, pooled, merge| Spec { train_models, pooled, merge };
    let any = |_: u16| true;

    // Model-specific facts, readings merged where they move together, and not merged.
    let merged = learn::learn(base, &labels, spec(all.clone(), false, true))?;
    let single = learn::learn(base, &labels, spec(all.clone(), false, false))?;
    let (lm, _) = eval::choose(base, &labels, &merged, cx.sel(Part::Dev, any), &eval::learned_candidates(&merged))?;
    let (ls, _) = eval::choose(base, &labels, &single, cx.sel(Part::Dev, any), &eval::learned_candidates(&single))?;
    let (ra, _) = eval::choose(base, &labels, &merged, cx.sel(Part::Dev, any), &eval::realloc_candidates())?;
    let rules = [Rule::Never, Rule::Realloc(1), ra, lm];
    let (test, drives) = cx.scores(&merged, cx.sel(Part::Test, any), &rules)?;
    let (stest, sdrives) = cx.scores(&single, cx.sel(Part::Test, any), &[ls])?;

    // Leave one model out: pooled facts from the other models, thresholds on their dev drives.
    let mut lomo = String::new();
    let mut transfers = 0;
    for m in 0..models.len() as u16 {
        let others: Vec<bool> = (0..models.len() as u16).map(|x| x != m).collect();
        let pooled = learn::learn(base, &labels, spec(others, true, true))?;
        let (lp, _) = eval::choose(base, &labels, &pooled, cx.sel(Part::Dev, |x| x != m), &eval::learned_candidates(&pooled))?;
        let (rp, _) = eval::choose(base, &labels, &pooled, cx.sel(Part::Dev, |x| x != m), &eval::realloc_candidates())?;
        let r = [Rule::Never, Rule::Realloc(1), rp, lp];
        let (c, d) = cx.scores(&pooled, cx.sel(Part::Test, |x| x == m), &r)?;
        let (cs, ds) = cx.scores(&merged, cx.sel(Part::Test, |x| x == m), &[lm])?;
        let ok = c[3].f1() > c[2].f1();
        transfers += usize::from(ok);
        writeln!(lomo, "#### Held out: {} ({} pooled facts from the other models; transfers: {})\n\n{HEAD}{}{}{}{}{}", models[m as usize], pooled.kept.len(), if ok { "yes" } else { "no" },
            row(&rule_name(&r[0], ""), &c[0], &d[0]), row(&rule_name(&r[1], ""), &c[1], &d[1]), row(&format!("{} (chosen on the other models' dev drives)", rule_name(&r[2], "")), &c[2], &d[2]),
            row(&rule_name(&r[3], "pooled facts from the other models"), &c[3], &d[3]), row(&rule_name(&lm, "this model's own facts (trained on its train drives)"), &cs[0], &ds[0])).ok();
    }
    let transfer = transfers >= TRANSFER_MODELS;

    // Pooled facts over every model serve unknown models only when they transferred.
    let pooled_all = learn::learn(base, &labels, spec(all.clone(), true, true))?;
    let (lpa, _) = eval::choose(base, &labels, &pooled_all, cx.sel(Part::Dev, any), &eval::learned_candidates(&pooled_all))?;
    let t = |r: Rule| if let Rule::Learned(x) = r { x } else { 0.0 };
    let mut sets = vec![FactSet { learned: &merged, threshold: t(lm) }];
    if transfer {
        sets.push(FactSet { learned: &pooled_all, threshold: t(lpa) });
    }
    let written = image::write(&sets, &models, dataset, image_out)?;

    let count = |p: Part| labels.parts.iter().filter(|&&x| x == p).count();
    let failed = |p: Part| labels.parts.iter().zip(&labels.fail_day).filter(|(x, f)| **x == p && f.is_some()).count();
    let mut s = String::new();
    writeln!(s, "## Data\n").ok();
    writeln!(s, "- Slice: {dataset}. Models: {}.", models.join(", ")).ok();
    writeln!(s, "- Drives: {} ({} failed in the slice). Split by a fixed hash of the serial: train {} ({} failed), dev {} ({} failed), test {} ({} failed).", serials.len(), labels.fail_day.iter().filter(|f| f.is_some()).count(), count(Part::Train), failed(Part::Train), count(Part::Dev), failed(Part::Dev), count(Part::Test), failed(Part::Test)).ok();
    writeln!(s, "- A drive-day is positive when the drive failed within the next {HORIZON} days; the last {HORIZON} days of the slice are left out. Test: {} drive-days, {} positive.\n", test[0].fn_ + test[0].tn, test[0].fn_).ok();
    writeln!(s, "## Correlated readings\n\nTwo readings are merged when, on train drive-days where either is non-zero, at least {:.0}% have both in the same range (and there are at least {MIN_DAYS} such days).\n", 100.0 * SAME_RANGE).ok();
    for (key, g) in &merged.groups {
        let mut seen: Vec<u8> = g.iter().copied().filter(|m| m.count_ones() > 1).collect();
        seen.dedup();
        seen.sort_unstable();
        seen.dedup();
        let list: Vec<String> = seen.iter().map(|&m| learn::readings_name(m)).collect();
        writeln!(s, "- {}: {}", models[*key as usize], if list.is_empty() { "none merged".into() } else { list.join("; ") }).ok();
    }
    writeln!(s, "\nFacts kept (>= {MIN_DRIVES} drives, >= {MIN_DAYS} drive-days, >= {MIN_LIFT}x the base rate): **{} merged** (was {} with every reading separate).\n", merged.kept.len(), single.kept.len()).ok();
    writeln!(s, "## Held-out results (test drives)\n\nThresholds chosen on dev drives by F1. Drive precision = drives flagged that failed in the slice (after the first flag) ÷ all drives flagged; days of warning = failure day − first flag, for those drives.\n").ok();
    writeln!(s, "{HEAD}{}{}{}{}{}", row(&rule_name(&rules[0], ""), &test[0], &drives[0]), row(&rule_name(&rules[1], ""), &test[1], &drives[1]), row(&format!("{} (chosen on dev)", rule_name(&rules[2], "")), &test[2], &drives[2]),
        row(&rule_name(&rules[3], "learned facts, merged"), &test[3], &drives[3]), row(&rule_name(&ls, "learned facts, not merged"), &stest[0], &sdrives[0])).ok();
    writeln!(s, "## Leave one model out\n\nFacts pooled over the other {} models (\"any model\"), thresholds chosen on those models' dev drives, tested on the held-out model's test drives. It transfers when the pooled facts beat the dev-chosen reallocated-sectors threshold (F1). Rule fixed before the run: pooled facts serve unknown models only if they transfer on at least {TRANSFER_MODELS} of {} models; otherwise an unknown model gets \"no data for this drive model\".\n\n**Result: transfers on {transfers} of {} models, so {}.**\n", models.len() - 1, models.len(), models.len(),
        if transfer { "unknown models are checked against pooled \"any model\" facts" } else { "unknown models get \"no data for this drive model\"" }).ok();
    s.push_str(&lomo);
    writeln!(s, "\n## Learned facts (merged, model-specific)\n\n{written} facts written to the image{}.\n\n| fact (observed) | drive-days | within {HORIZON} d of failure | rate | drives | failed drives | lift |\n|---|---|---|---|---|---|---|", if transfer { " (model-specific plus pooled \"any model\")" } else { "" }).ok();
    let mut kept: Vec<_> = merged.kept.iter().collect();
    kept.sort_by(|a, b| b.1.total_cmp(a.1));
    for (c, _) in kept {
        let n = &merged.counts[c];
        writeln!(s, "| {} | {} | {} | {:.1}% | {} | {} | {:.1}x |", learn::name(c, &models), n.days, n.pos_days, 100.0 * n.rate(), n.drives, n.pos_drives, merged.lift(c)).ok();
    }
    Ok(s)
}
