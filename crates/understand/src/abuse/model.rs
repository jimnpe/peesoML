//! The second reader: a linear model over the words and word pairs of a line. Its weights are in
//! `data/crisis/abuse-weights.tsv`, one word or pair a line, and are learned by
//! `cargo run -p understand --example train_abuse` from wordings kept apart from every test.

use std::collections::HashMap;
use std::sync::LazyLock;

const WEIGHTS: &str = include_str!("../../../../data/crisis/abuse-weights.tsv");
/// How sure it has to be. Set on ordinary messages, never on a test set.
pub const THRESHOLD: f32 = 1.5;

/// The words, and each word with the one after it; a line's start and end count as words.
pub fn features(w: &[String]) -> Vec<String> {
    let padded: Vec<&str> = ["^"].into_iter().chain(w.iter().map(String::as_str)).chain(["$"]).collect();
    let mut out: Vec<String> = w.to_vec();
    out.extend(padded.windows(2).map(|p| p.join(" ")));
    out.sort();
    out.dedup();
    out
}

static TABLE: LazyLock<HashMap<&'static str, f32>> = LazyLock::new(|| {
    WEIGHTS.lines().filter(|l| !l.starts_with('#')).filter_map(|l| l.split_once('\t')).filter_map(|(f, v)| Some((f, v.parse().ok()?))).collect()
});

/// Above zero leans towards a disclosure.
pub fn score(w: &[String]) -> f32 {
    let bias = TABLE.get("(bias)").copied().unwrap_or(0.0);
    let f = features(w);
    // Scaled by length, so a long message isn't a disclosure for being long.
    let scale = (f.len() as f32).sqrt().max(1.0);
    bias + f.iter().filter_map(|f| TABLE.get(f.as_str())).sum::<f32>() * 4.0 / scale
}
