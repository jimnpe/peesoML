//! Per-concept prediction error over time (Part 2 needs it). For each concept that appears
//! in a paragraph we tried to predict: how often it appeared, how often the prediction's
//! top-K concepts missed it, and an exponential moving average of the miss rate. Memory is
//! bounded by the number of distinct concepts; snapshots are appended to a TSV log.

use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;
use std::fs::OpenOptions;
use std::io::{self, Write};
use std::path::Path;

/// Weight of the newest observation in the moving average.
pub const EMA_ALPHA: f32 = 0.05;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ConceptError {
    pub seen: u32,
    pub missed: u32,
    pub ema_miss: f32,
}

#[derive(Clone, Debug, Default)]
pub struct ConceptErrors {
    pub by_concept: HashMap<u64, ConceptError>,
}

impl ConceptErrors {
    /// Records one prediction: every concept of the real next paragraph is a hit if it is
    /// among the predicted concepts, otherwise a miss.
    pub fn record(&mut self, actual: &[(u64, u16)], predicted: &[u64]) {
        let predicted: HashSet<u64> = predicted.iter().copied().collect();
        for (id, _) in actual {
            let miss = !predicted.contains(id);
            let e = self.by_concept.entry(*id).or_default();
            if e.seen == 0 {
                e.ema_miss = f32::from(u8::from(miss));
            } else {
                e.ema_miss += EMA_ALPHA * (f32::from(u8::from(miss)) - e.ema_miss);
            }
            e.seen += 1;
            e.missed += u32::from(miss);
        }
    }

    /// Appends the `top` most-seen concepts as `books\tpairs\tconcept\tseen\tmissed\tema_miss`.
    pub fn append_snapshot(&self, path: &Path, books: usize, pairs: u64, top: usize) -> io::Result<()> {
        let new = !path.exists();
        let mut rows: Vec<(&u64, &ConceptError)> = self.by_concept.iter().collect();
        rows.sort_unstable_by(|a, b| b.1.seen.cmp(&a.1.seen).then(a.0.cmp(b.0)));
        let mut s = String::new();
        if new {
            s.push_str("books\tpairs\tconcept\tseen\tmissed\tema_miss\n");
        }
        for (id, e) in rows.into_iter().take(top) {
            let _ = writeln!(s, "{books}\t{pairs}\t{id:016x}\t{}\t{}\t{:.4}", e.seen, e.missed, e.ema_miss);
        }
        OpenOptions::new().create(true).append(true).open(path)?.write_all(s.as_bytes())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_hits_and_misses_per_concept() {
        let mut e = ConceptErrors::default();
        e.record(&[(1, 1), (2, 3)], &[1, 9]);
        e.record(&[(1, 1)], &[5]);
        let one = e.by_concept[&1];
        assert_eq!((one.seen, one.missed), (2, 1));
        assert!(one.ema_miss > 0.0 && one.ema_miss < 0.1);
        assert_eq!(e.by_concept[&2].missed, 1);
    }
}
