//! Prints what the extractors read in each line of stdin ("number|duration|unit|when<TAB>text"),
//! for scripts/extract_test.py. The clock stands at 2013-02-12 04:30, as in Duckling's examples.

use std::io::{self, BufRead};

use understand::calendar::{Date, Moment};
use understand::token::tokens;
use understand::when::{Grain, find};
use understand::{amount, number};

fn main() {
    let now = Moment { date: Date { y: 2013, m: 2, d: 12 }, time: (4, 30, 0) };
    for line in io::stdin().lock().lines().map_while(Result::ok) {
        let (kind, text) = line.split_once('\t').unwrap_or(("when", &line));
        let t = tokens(text);
        let found = match kind {
            "number" => (0..t.len()).find_map(|i| number::at(&t, i)).map(|n| fmt(n.0)),
            "duration" => (0..t.len()).find_map(|i| amount::duration(&t, i)).map(|(d, _)| match (d.months, d.seconds) {
                (m, 0.0) => format!("{m}mo"),
                (m, s) => format!("{}s", (m / 12.0).floor() * f64::from(amount::YEAR) + (m % 12.0) * f64::from(amount::MONTH) + s),
            }),
            "unit" => (0..t.len()).find_map(|i| amount::amount(&t, i)).map(|(a, _)| format!("{} {}", a.unit, fmt(a.value))),
            _ => find(text, now).map(|w| match (w.grain, w.time) {
                (_, Some((h, m, s))) => format!("{} {h:02}:{m:02}:{s:02}", w.date),
                (Grain::Year, _) => format!("{:04}", w.date.y),
                (Grain::Month, _) => format!("{:04}-{:02}", w.date.y, w.date.m),
                (Grain::Week, _) => format!("week {}", w.date),
                _ => w.date.to_string(),
            }),
        };
        println!("{}", found.unwrap_or_else(|| "-".into()));
    }
}

/// As Python's "%g".
fn fmt(n: f64) -> String {
    format!("{n}")
}
