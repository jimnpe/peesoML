//! Counting which readings come before a failure, on train drives only. A condition is a
//! (model, group of readings, value range); for each one we count drive-days and drives, and
//! how many of them were within [`HORIZON`] days before the drive failed. Readings that move
//! together (see [`groups`]) are merged into one condition listing all of them. Facts can be
//! model-specific or pooled over the training models (to test transfer to an unseen model).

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
/// this many train drives and drive-days, at least twice the base rate.
pub const MIN_DRIVES: usize = 10;
pub const MIN_DAYS: u64 = 100;
pub const MIN_LIFT: f64 = 2.0;
/// Two readings move together when, on train drive-days where either is non-zero, at least
/// this share have both in the same range (and there are at least [`MIN_DAYS`] such days).
pub const SAME_RANGE: f64 = 0.95;
/// The model key of pooled facts (learned over all training models together).
pub const POOLED: u16 = u16::MAX;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Cond {
    pub model: u16,
    /// Bit i set: reading i of [`READINGS`] (several bits: merged readings).
    pub readings: u8,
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

/// Failure day and held-out part per drive, and the slice's last day.
pub struct Labels {
    pub fail_day: Vec<Option<i32>>,
    pub parts: Vec<Part>,
    pub models: Vec<u16>,
    pub last_day: i32,
}

impl Labels {
    pub fn open(base: &Path) -> io::Result<Self> {
        let (serials, _) = slice::drives(base)?;
        let mut fail_day = vec![None; serials.len()];
        let mut models = vec![0u16; serials.len()];
        let mut last_day = i32::MIN;
        slice::each(base, |r| {
            last_day = last_day.max(r.day);
            models[r.drive as usize] = r.model;
            if r.failure && fail_day[r.drive as usize].is_none() {
                fail_day[r.drive as usize] = Some(r.day);
            }
        })?;
        Ok(Self { fail_day, parts: serials.iter().map(|s| part(s)).collect(), models, last_day })
    }

    /// `None` for days whose next [`HORIZON`] days run past the slice (their future is
    /// unknown); otherwise whether the drive failed within them.
    pub fn label(&self, r: &Rec) -> Option<bool> {
        (r.day <= self.last_day - HORIZON).then(|| self.fail_day[r.drive as usize].is_some_and(|f| f >= r.day && f - r.day < HORIZON))
    }
}

/// What to learn from: train drives of these models, per model or pooled, merged or not.
#[derive(Clone, Debug)]
pub struct Spec {
    pub train_models: Vec<bool>,
    pub pooled: bool,
    pub merge: bool,
}

impl Spec {
    pub fn key(&self, model: u16) -> u16 {
        if self.pooled { POOLED } else { model }
    }
}

pub struct Learned {
    pub spec: Spec,
    /// Per model key: the group mask of each reading (just its own bit when not merged).
    pub groups: BTreeMap<u16, [u8; 6]>,
    pub counts: BTreeMap<Cond, Count>,
    /// Per model key: (drive-days, drive-days before a failure).
    pub base: BTreeMap<u16, (u64, u64)>,
    pub kept: BTreeMap<Cond, f64>,
}

const SINGLE: [u8; 6] = [1, 2, 4, 8, 16, 32];

impl Learned {
    pub fn base_rate(&self, key: u16) -> f64 {
        let (n, k) = self.base.get(&key).copied().unwrap_or((0, 0));
        k as f64 / n.max(1) as f64
    }

    pub fn lift(&self, c: &Cond) -> f64 {
        self.counts[c].rate() / self.base_rate(c.model).max(f64::MIN_POSITIVE)
    }

    /// The record's conditions: one per group of readings it reports (a merged group takes
    /// the highest range among its readings).
    pub fn conds(&self, r: &Rec) -> Vec<Cond> {
        let key = self.spec.key(r.model);
        let g = self.groups.get(&key).unwrap_or(&SINGLE);
        let mut out: Vec<Cond> = Vec::with_capacity(6);
        for (i, v) in r.readings.iter().enumerate() {
            let Some(v) = v else { continue };
            match out.iter_mut().find(|c| c.readings == g[i]) {
                Some(c) => c.bin = c.bin.max(bin(*v)),
                None => out.push(Cond { model: key, readings: g[i], bin: bin(*v) }),
            }
        }
        out
    }

    /// The highest kept rate among the record's conditions and the condition it came from.
    pub fn best(&self, r: &Rec) -> Option<(f64, Cond)> {
        self.conds(r).into_iter().filter_map(|c| self.kept.get(&c).map(|&s| (s, c))).max_by(|a, b| a.0.total_cmp(&b.0))
    }

    pub fn score(&self, r: &Rec) -> f64 {
        self.best(r).map_or(0.0, |b| b.0)
    }
}

fn train<'a>(spec: &'a Spec, labels: &'a Labels) -> impl Fn(&Rec) -> Option<bool> + 'a {
    move |r| (labels.parts[r.drive as usize] == Part::Train && spec.train_models[r.model as usize]).then(|| labels.label(r)).flatten()
}

/// Per model key, which readings move together on train drive-days (union of agreeing pairs).
pub fn groups(base: &Path, labels: &Labels, spec: &Spec) -> io::Result<BTreeMap<u16, [u8; 6]>> {
    // (either non-zero, same range) per key and pair.
    let mut agree: BTreeMap<(u16, usize, usize), (u64, u64)> = BTreeMap::new();
    let is_train = train(spec, labels);
    slice::each(base, |r| {
        if is_train(r).is_none() {
            return;
        }
        for i in 0..6 {
            for j in i + 1..6 {
                if let (Some(a), Some(b)) = (r.readings[i], r.readings[j])
                    && (a > 0 || b > 0)
                {
                    let e = agree.entry((spec.key(r.model), i, j)).or_default();
                    e.0 += 1;
                    e.1 += u64::from(bin(a) == bin(b));
                }
            }
        }
    })?;
    let mut out: BTreeMap<u16, [u8; 6]> = BTreeMap::new();
    for (&(key, i, j), &(n, same)) in &agree {
        let g = out.entry(key).or_insert(SINGLE);
        if spec.merge && n >= MIN_DAYS && same as f64 >= SAME_RANGE * n as f64 {
            let m = g[i] | g[j];
            for x in g.iter_mut() {
                if *x & m != 0 {
                    *x = m;
                }
            }
        }
    }
    Ok(out)
}

pub fn learn(base: &Path, labels: &Labels, spec: Spec) -> io::Result<Learned> {
    let groups = groups(base, labels, &spec)?;
    let mut l = Learned { spec, groups, counts: BTreeMap::new(), base: BTreeMap::new(), kept: BTreeMap::new() };
    let (mut seen, mut seen_pos) = (HashSet::new(), HashSet::new());
    let (mut counts, mut base_n) = (BTreeMap::<Cond, Count>::new(), BTreeMap::<u16, (u64, u64)>::new());
    let is_train = train(&l.spec, labels);
    slice::each(base, |r| {
        let Some(pos) = is_train(r) else { return };
        let b = base_n.entry(l.spec.key(r.model)).or_default();
        b.0 += 1;
        b.1 += u64::from(pos);
        for c in l.conds(r) {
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
    drop(is_train);
    (l.counts, l.base) = (counts, base_n);
    l.kept = l
        .counts
        .iter()
        .filter(|(c, n)| c.bin > 0 && n.drives >= MIN_DRIVES && n.days >= MIN_DAYS && n.pos_days > 0)
        .filter(|(c, _)| l.lift(c) >= MIN_LIFT)
        .map(|(c, n)| (*c, n.rate()))
        .collect();
    Ok(l)
}

/// The readings of a condition in plain words: "current pending sectors (smart 197) and
/// offline uncorrectable sectors (smart 198)".
pub fn readings_name(mask: u8) -> String {
    let parts: Vec<String> = READINGS.iter().enumerate().filter(|(i, _)| mask & (1 << i) != 0).map(|(_, (id, what))| format!("{what} (smart {id})")).collect();
    parts.join(" and ")
}

/// Plain name of a condition: "st12000nm0008: current pending sectors (smart 197) 10-99".
pub fn name(c: &Cond, models: &[String]) -> String {
    let model = if c.model == POOLED { "any model".to_string() } else { models[c.model as usize].to_lowercase() };
    format!("{model}: {} {}", readings_name(c.readings), BINS[c.bin as usize])
}
