//! The matcher: one weight per feature, and "none of these" as an answer of its own. Its
//! confidence is the share of the answer among all candidates and none, so it can be read as a
//! chance, and every match can say what pushed it for or against.

use std::fs;
use std::io;
use std::path::Path;

use crate::features::{FEATURES, GROUPS, N, Row};

/// One entry to learn from or to answer.
pub struct Case {
    pub rows: Vec<Row>,
    /// Which candidates are right. None: the right answer is silence.
    pub right: Vec<bool>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Model {
    pub weights: [f32; N],
    /// Below this confidence it stays silent.
    pub cutoff: f32,
}

fn score(w: &[f32; N], r: &Row) -> f32 {
    w.iter().zip(r).map(|(a, b)| a * b).sum()
}

/// Each candidate's chance. What is missing from 1 is the chance of "none of these".
fn chances(w: &[f32; N], rows: &[Row]) -> Vec<f32> {
    let s: Vec<f32> = rows.iter().map(|r| score(w, r)).collect();
    let top = s.iter().copied().fold(0.0, f32::max);
    let all = (-top).exp() + s.iter().map(|x| (x - top).exp()).sum::<f32>();
    s.iter().map(|x| (x - top).exp() / all).collect()
}

/// Rounds over all cases, and how strongly weights are held near zero.
const ROUNDS: usize = 1500;
const HOLD: f32 = 1e-4;

/// Features listed in `off` keep the weight 0. The same cases always give the same model.
pub fn train(cases: &[Case], off: &[usize]) -> Model {
    let mut w = [0.0f32; N];
    let (mut m, mut s) = ([0.0f32; N], [0.0f32; N]);
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get()).min(4);
    // Fixed blocks, added up in order, so the number of cores doesn't change the sum.
    let blocks: Vec<&[Case]> = cases.chunks(cases.len().div_ceil(16).max(1)).collect();
    for round in 1..=ROUNDS {
        let parts: Vec<[f64; N]> = std::thread::scope(|t| {
            let run: Vec<_> = blocks.chunks(blocks.len().div_ceil(threads).max(1)).map(|b| t.spawn(move || b.iter().map(|c| slope(&w, c)).collect::<Vec<_>>())).collect();
            run.into_iter().flat_map(|h| h.join().expect("no panic in the sums")).collect()
        });
        for i in (0..N).filter(|i| !off.contains(i)) {
            let g = (parts.iter().map(|p| p[i]).sum::<f64>() / cases.len().max(1) as f64) as f32 + HOLD * w[i];
            m[i] = 0.9 * m[i] + 0.1 * g;
            s[i] = 0.99 * s[i] + 0.01 * g * g;
            let (a, b) = (m[i] / (1.0 - 0.9f32.powi(round as i32)), s[i] / (1.0 - 0.99f32.powi(round as i32)));
            let step = 0.1 * (1.0 - round as f32 / (ROUNDS + 1) as f32);
            w[i] -= step * a / (b.sqrt() + 1e-8);
        }
    }
    Model { weights: w, cutoff: 1.0 }
}

fn slope(w: &[f32; N], cases: &[Case]) -> [f64; N] {
    let mut g = [0.0f64; N];
    for c in cases.iter().filter(|c| !c.rows.is_empty()) {
        let p = chances(w, &c.rows);
        let right: f32 = p.iter().zip(&c.right).filter(|x| *x.1).map(|x| x.0).sum();
        let any = c.right.iter().any(|r| *r);
        for ((row, p), is) in c.rows.iter().zip(&p).zip(&c.right) {
            let want = if any && *is { p / right.max(1e-9) } else { 0.0 };
            for i in 0..N {
                g[i] += f64::from((p - want) * row[i]);
            }
        }
    }
    g
}

impl Model {
    /// The best candidate and its confidence, whatever the cut-off.
    pub fn best(&self, rows: &[Row]) -> Option<(usize, f32)> {
        chances(&self.weights, rows).into_iter().enumerate().fold(None, |best: Option<(usize, f32)>, x| if best.is_none_or(|b| x.1 > b.1) { Some(x) } else { best })
    }

    /// The answer, or nothing.
    pub fn answer(&self, rows: &[Row]) -> Option<(usize, f32)> {
        self.best(rows).filter(|b| b.1 >= self.cutoff)
    }

    /// How much each group of features pushed a candidate for (+) or against (-), in `GROUPS`
    /// order. The numbers add up to its score.
    pub fn why(&self, row: &Row) -> [f32; GROUPS.len()] {
        GROUPS.map(|g| (0..N).filter(|i| FEATURES[*i].1 == g).map(|i| self.weights[i] * row[i]).sum())
    }

    pub fn write(&self, path: &Path) -> io::Result<()> {
        let mut t = format!("#cutoff\t{}\n", self.cutoff);
        for (w, (name, group)) in self.weights.iter().zip(FEATURES) {
            t += &format!("{group}\t{name}\t{w}\n");
        }
        fs::write(path, t)
    }

    pub fn read(path: &Path) -> io::Result<Self> {
        let text = fs::read_to_string(path)?;
        let bad = || io::Error::new(io::ErrorKind::InvalidData, format!("{} is not a matcher of this version", path.display()));
        let mut lines = text.lines();
        let cutoff = lines.next().and_then(|l| l.strip_prefix("#cutoff\t")).and_then(|c| c.parse().ok()).ok_or_else(bad)?;
        let mut weights = [0.0; N];
        for (w, (name, group)) in weights.iter_mut().zip(FEATURES) {
            *w = lines.next().and_then(|l| l.strip_prefix(&format!("{group}\t{name}\t"))).and_then(|x| x.parse().ok()).ok_or_else(bad)?;
        }
        Ok(Self { weights, cutoff })
    }
}

/// The range a share is likely in (95%, Wilson), for `k` of `n`.
pub fn range(k: usize, n: usize) -> (f64, f64) {
    wilson(k, n, 1.96)
}

fn wilson(k: usize, n: usize, z: f64) -> (f64, f64) {
    if n == 0 {
        return (0.0, 1.0);
    }
    let (k, n) = (k as f64, n as f64);
    let (p, d) = (k / n, 1.0 + z * z / n);
    let (mid, half) = ((p + z * z / (2.0 * n)) / d, z / d * (p * (1.0 - p) / n + z * z / (4.0 * n * n)).sqrt());
    ((mid - half).max(0.0), (mid + half).min(1.0))
}

/// The lowest cut-off at which, by these answers, the true share of false ones is at or under
/// `most` with nine chances in ten. `given`: confidence and whether it was right. Above 1 when nothing does: always silent.
pub fn cutoff(mut given: Vec<(f32, bool)>, most: f64) -> f32 {
    given.sort_by(|a, b| b.0.total_cmp(&a.0));
    let (mut wrong, mut best) = (0, 1.1);
    for (i, (c, right)) in given.iter().enumerate() {
        wrong += usize::from(!right);
        let last_of_its_kind = given.get(i + 1).is_none_or(|n| n.0 < *c);
        if last_of_its_kind && wilson(wrong, i + 1, 1.2816).1 <= most {
            best = *c;
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(known: f32, fits: f32) -> Row {
        let mut r = [0.0; N];
        (r[0], r[1], r[10], r[20]) = (1.0, 1.0, fits, known);
        r
    }

    #[test]
    fn learns_the_clue_that_matters_and_to_say_none() {
        let mut cases = Vec::new();
        for i in 0..300 {
            let k = (i % 7) as f32 / 7.0;
            cases.push(Case { rows: vec![row(k, 0.0), row(0.5, 0.9)], right: vec![false, true] });
            cases.push(Case { rows: vec![row(k, 0.05)], right: vec![false] });
        }
        let mut m = train(&cases, &[]);
        m.cutoff = 0.5;
        assert_eq!(m, { let mut again = train(&cases, &[]); again.cutoff = 0.5; again });
        assert_eq!(m.answer(&[row(1.0, 0.0), row(0.1, 0.9)]).unwrap().0, 1);
        assert_eq!(m.answer(&[row(1.0, 0.0)]), None, "none of these");
        assert_eq!(m.answer(&[]), None);
        let why = m.why(&row(0.1, 0.9));
        assert!((why.iter().sum::<f32>() - score(&m.weights, &row(0.1, 0.9))).abs() < 1e-3);
        assert!(why[2] > why[5], "the definition pushed more than fame: {why:?}");
        assert_eq!(train(&cases, &[10]).weights[10], 0.0);
        let file = std::env::temp_dir().join(format!("matcher-{}", std::process::id()));
        m.write(&file).unwrap();
        assert_eq!(Model::read(&file).unwrap(), m);
        fs::remove_file(file).unwrap();
    }

    #[test]
    fn the_cutoff_leaves_room_for_chance() {
        let sure: Vec<(f32, bool)> = (0..1000).map(|i| (0.9, i % 50 != 0)).chain((0..1000).map(|i| (0.5, i % 5 != 0))).collect();
        assert_eq!(cutoff(sure, 0.05), 0.9);
        assert!(cutoff(vec![(0.9, true); 10], 0.05) > 1.0, "ten right ones prove too little");
        let (low, high) = range(5, 100);
        assert!(low > 0.02 && low < 0.03 && high > 0.11 && high < 0.12);
    }
}
