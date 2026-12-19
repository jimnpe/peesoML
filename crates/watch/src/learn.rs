//! Counting which readings come before a failure, on train drives only. A condition is a
//! (model, reading, value range); for each one we count drive-days and drives, and how many
//! of them were within [`HORIZON`] days before the drive failed.

use std::collections::{BTreeMap, HashSet};
use std::io;
use std::path::Path;

use crate::slice::{self, Rec};
use crate::{HORIZON, Part, READINGS, part};

/// Value ranges of a raw reading: 0, 1, 2–9, 10–99, 100 and more.
pub const BINS: [&str; 5] = ["0", "1", "2-9", "10-99", "100+"];

pub fn bin(v: u32) -> u8 {
    match v {
        0 => 0,
        1 => 1,
        2..=9 => 2,
        10..=99 => 3,
        _ => 4,
    }
}

/// Fixed keep rules, set before any result was seen: a non-zero range, seen on at least
/// this many train drives and drive-days, at least twice the model's base rate.
pub const MIN_DRIVES: usize = 10;
pub const MIN_DAYS: u64 = 100;
pub const MIN_LIFT: f64 = 2.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Cond {
    pub model: u16,
    pub reading: u8,
    pub bin: u8,
}

#[derive(Default, Clone, Debug)]
pub struct Count {
    pub days: u64,
    pub pos_days: u64,
    pub drives: usize,
    pub pos_drives: usize,
}

impl Count {
    pub fn rate(&self) -> f64 {
        self.pos_days as f64 / self.days.max(1) as f64
    }
}

/// Failure day per drive and the slice's last day.
pub struct Labels {
    pub fail_day: Vec<Option<i32>>,
    pub parts: Vec<Part>,
    pub last_day: i32,
}

impl Labels {
    pub fn open(base: &Path) -> io::Result<Self> {
        let (serials, _) = slice::drives(base)?;
        let mut fail_day = vec![None; serials.len()];
        let mut last_day = i32::MIN;
        slice::each(base, |r| {
            last_day = last_day.max(r.day);
            if r.failure && fail_day[r.drive as usize].is_none() {
                fail_day[r.drive as usize] = Some(r.day);
            }
        })?;
        Ok(Self { fail_day, parts: serials.iter().map(|s| part(s)).collect(), last_day })
    }

    /// `None` for days whose next [`HORIZON`] days run past the slice (their future is
    /// unknown); otherwise whether the drive failed within them.
    pub fn label(&self, r: &Rec) -> Option<bool> {
        (r.day <= self.last_day - HORIZON).then(|| self.fail_day[r.drive as usize].is_some_and(|f| f >= r.day && f - r.day < HORIZON))
    }
}

pub struct Learned {
    pub counts: BTreeMap<Cond, Count>,
    /// Per model: (drive-days, drive-days before a failure).
    pub base: Vec<(u64, u64)>,
    pub kept: BTreeMap<Cond, f64>,
}

impl Learned {
    pub fn base_rate(&self, model: u16) -> f64 {
        let (n, k) = self.base[model as usize];
        k as f64 / n.max(1) as f64
    }

    pub fn lift(&self, c: &Cond) -> f64 {
        self.counts[c].rate() / self.base_rate(c.model).max(f64::MIN_POSITIVE)
    }

    /// The highest kept rate among the record's conditions (0 when none applies).
    pub fn score(&self, r: &Rec) -> f64 {
        conds(r).filter_map(|c| self.kept.get(&c)).fold(0.0, |a, &b| a.max(b))
    }
}

pub fn conds(r: &Rec) -> impl Iterator<Item = Cond> + '_ {
    r.readings.iter().enumerate().filter_map(|(i, v)| v.map(|v| Cond { model: r.model, reading: i as u8, bin: bin(v) }))
}

pub fn learn(base: &Path, labels: &Labels, models: usize) -> io::Result<Learned> {
    let mut counts: BTreeMap<Cond, Count> = BTreeMap::new();
    let (mut seen, mut seen_pos) = (HashSet::new(), HashSet::new());
    let mut base_n = vec![(0u64, 0u64); models];
    slice::each(base, |r| {
        if labels.parts[r.drive as usize] != Part::Train {
            return;
        }
        let Some(pos) = labels.label(r) else { return };
        let b = &mut base_n[r.model as usize];
        b.0 += 1;
        b.1 += u64::from(pos);
        for c in conds(r) {
            let n = counts.entry(c).or_default();
            n.days += 1;
            n.pos_days += u64::from(pos);
            if seen.insert((c, r.drive)) {
                n.drives += 1;
            }
            if pos && seen_pos.insert((c, r.drive)) {
                n.pos_drives += 1;
            }
        }
    })?;
    let mut l = Learned { counts, base: base_n, kept: BTreeMap::new() };
    let kept: BTreeMap<Cond, f64> = l
        .counts
        .iter()
        .filter(|(c, n)| c.bin > 0 && n.drives >= MIN_DRIVES && n.days >= MIN_DAYS && n.pos_days > 0)
        .filter(|(c, _)| l.lift(c) >= MIN_LIFT)
        .map(|(c, n)| (*c, n.rate()))
        .collect();
    l.kept = kept;
    Ok(l)
}

/// Plain name of a condition: "ST12000NM0008: current pending sectors (SMART 197) 10-99".
pub fn name(c: &Cond, models: &[String]) -> String {
    let (id, what) = READINGS[c.reading as usize];
    format!("{}: {what} (smart {id}) {}", models[c.model as usize].to_lowercase(), BINS[c.bin as usize])
}
