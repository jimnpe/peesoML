//! Part A on real paragraphs: the current matcher against the same matcher with FlyHash
//! candidates, on the same texts (in memory only). Reports changed matches and time per word.

use std::fmt::Write as _;
use std::time::Instant;

use crate::encode::memory::ConceptMemory;
use crate::encode::{MatchKind, match_paragraph};

pub struct MatcherRun {
    pub matches: usize,
    pub fuzzy: usize,
    pub content_words: usize,
    /// Wall time of matching every paragraph once, from a cold fuzzy cache.
    pub match_secs: f64,
    /// Words that reached the fuzzy step (4+ letters, no exact/lemma match), and the time of
    /// their candidate lookup plus scoring.
    pub fuzzy_words: usize,
    pub fuzzy_secs: f64,
    /// Per paragraph: surface → concept name and kind.
    pub per_paragraph: Vec<Vec<(String, String, MatchKind)>>,
}

fn words(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric()).filter(|w| w.chars().count() >= 4).map(str::to_lowercase).collect()
}

pub fn run(memory: &mut ConceptMemory, texts: &[&str]) -> MatcherRun {
    let started = Instant::now();
    let all: Vec<_> = texts.iter().map(|t| match_paragraph(memory, t)).collect();
    let match_secs = started.elapsed().as_secs_f64();
    let mut lookups: Vec<String> = texts.iter().flat_map(|t| words(t)).filter(|w| memory.exact(w).is_none()).collect();
    lookups.sort();
    lookups.dedup();
    let started = Instant::now();
    for w in &lookups {
        std::hint::black_box(memory.fuzzy_detail(w));
    }
    let fuzzy_secs = started.elapsed().as_secs_f64();
    let name = |m: &ConceptMemory, id: u64| m.name_of(id).map_or_else(|| id.to_string(), str::to_string);
    let per_paragraph: Vec<Vec<(String, String, MatchKind)>> = all
        .iter()
        .map(|p| p.matches.iter().map(|m| (m.surface.clone(), name(memory, m.concept), m.kind.clone())).collect())
        .collect();
    MatcherRun {
        matches: all.iter().map(|p| p.matches.len()).sum(),
        fuzzy: all.iter().flat_map(|p| &p.matches).filter(|m| m.kind == MatchKind::Fuzzy).count(),
        content_words: all.iter().map(|p| p.content_words).sum(),
        match_secs,
        fuzzy_words: lookups.len(),
        fuzzy_secs,
        per_paragraph,
    }
}

/// Old versus FlyHash on the same paragraphs: totals, timing and every match that differs.
pub fn format(old: &MatcherRun, fly: &MatcherRun) -> String {
    let mut s = String::from("\nFlyHash candidates for the fuzzy step (same paragraphs, same scorer and rules):\n\n");
    let _ = writeln!(s, "| matcher | matches | fuzzy matches | match rate | µs per word (whole matcher) | µs per fuzzy lookup |");
    let _ = writeln!(s, "|---|---|---|---|---|---|");
    for (label, r) in [("old (trigram postings)", old), ("FlyHash", fly)] {
        let _ = writeln!(
            s,
            "| {label} | {} | {} | {:.3} | {:.1} | {:.1} |",
            r.matches,
            r.fuzzy,
            r.matches as f64 / r.content_words.max(1) as f64,
            1e6 * r.match_secs / r.content_words.max(1) as f64,
            1e6 * r.fuzzy_secs / r.fuzzy_words.max(1) as f64,
        );
    }
    let _ = writeln!(s, "\n{} content words; {} distinct words reached the fuzzy step.", old.content_words, old.fuzzy_words);
    let mut changed = 0;
    for (i, (a, b)) in old.per_paragraph.iter().zip(&fly.per_paragraph).enumerate() {
        if a != b {
            changed += 1;
            let _ = writeln!(s, "paragraph {}: old {:?}", i + 1, a.iter().filter(|m| !b.contains(m)).collect::<Vec<_>>());
            let _ = writeln!(s, "paragraph {}: FlyHash {:?}", i + 1, b.iter().filter(|m| !a.contains(m)).collect::<Vec<_>>());
        }
    }
    let _ = writeln!(s, "Paragraphs whose matches differ: {changed} of {}.", old.per_paragraph.len());
    s
}
