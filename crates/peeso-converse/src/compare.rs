//! The before/after table of a data build: older sentences next to what the current grammar
//! says for the same frames.

use std::collections::HashSet;

use crate::Pair;
use crate::grammar::Grammar;
use crate::phrasing::{Variants, fnv, realise};

fn gist(s: &str) -> HashSet<String> {
    s.to_lowercase().split(|c: char| !c.is_alphanumeric() && c != '\'').filter(|w| !matches!(*w, "" | "a" | "an" | "the" | "is" | "are")).map(str::to_string).collect()
}

/// 30 frames from an older build next to what the current grammar says for them, in the same
/// wording (the current variant whose words match the old sentence best).
pub fn before_after(old: Vec<Pair>, v: &Variants, g: &Grammar) -> String {
    let mut seen = HashSet::new();
    let mut rows: Vec<Pair> = old.into_iter().filter(|p| p.source == "graph" && seen.insert(serde_json::to_string(&p.frame).unwrap_or_default())).collect();
    rows.sort_by_key(|p| fnv(&p.text));
    let mut out = String::from("| before | after |\n|---|---|\n");
    let mut n = 0;
    for p in &rows {
        let old = gist(&p.text);
        let overlap = |s: &String| gist(s).intersection(&old).count() * 100 / old.len().max(1) - gist(s).difference(&old).count();
        let Some(new) = realise(v, &p.frame, g, fnv(&p.text), 20).into_iter().max_by_key(overlap) else { continue };
        if new != p.text && n < 30 {
            out += &format!("| {} | {new} |\n", p.text);
            n += 1;
        }
    }
    out
}
