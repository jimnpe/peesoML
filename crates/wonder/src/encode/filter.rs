//! Paragraphs that carry no prose for the encoder: too short, illustration captions, title
//! and author lines, verse-numbered lines, and front or back matter (contents, indexes,
//! transcriber and production notes). Skipped paragraphs are never stored.

use super::tokens::content_word_count;

/// Fewest content words a kept paragraph has.
pub const MIN_CONTENT_WORDS: usize = 8;

/// Why a paragraph is skipped, or `None` to keep it.
pub fn skip_reason(text: &str) -> Option<&'static str> {
    let t = text.trim();
    let lower = t.to_lowercase();
    let words: Vec<&str> = t.split_whitespace().collect();
    if lower.starts_with("[illustration") || lower.starts_with("[picture") || lower.starts_with("illustration:") {
        return Some("illustration caption");
    }
    // "04:018:016 And ..." or "3:16 For ..." (Bible-style verse numbers).
    let first = words.first().copied().unwrap_or("");
    if first.contains(':') && first.split(':').all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit())) {
        return Some("verse-numbered line");
    }
    const MATTER: &[&str] = &[
        "transcriber", "produced by", "e-text", "etext", "ebook", "e-book", "project gutenberg", "copyright",
        "all rights reserved", "printed by", "table of contents", "list of illustrations",
    ];
    if words.len() < 40 && MATTER.iter().any(|m| lower.contains(m)) {
        return Some("front or back matter");
    }
    if matches!(lower.trim_matches(|c: char| !c.is_alphanumeric()), "the end" | "contents" | "index" | "finis") {
        return Some("front or back matter");
    }
    let tokens = words.len().max(1);
    let numeric = words.iter().filter(|w| w.trim_matches(|c: char| !c.is_alphanumeric()).chars().any(|c| c.is_ascii_digit())).count();
    if numeric * 100 / tokens >= 15 && tokens >= 4 {
        return Some("front or back matter");
    }
    if words.len() < 20 {
        let alpha: Vec<&&str> = words.iter().filter(|w| w.chars().any(char::is_alphabetic)).collect();
        let capital = alpha.iter().filter(|w| w.chars().find(|c| c.is_alphabetic()).is_some_and(char::is_uppercase)).count();
        if lower.starts_with("by ") || lower.starts_with("author of") || lower.starts_with("translated by") {
            return Some("title or author line");
        }
        if !alpha.is_empty() && capital * 100 / alpha.len() >= 70 {
            return Some("title or author line");
        }
    }
    if content_word_count(t) < MIN_CONTENT_WORDS {
        return Some("fewer than 8 content words");
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_prose_and_skips_non_prose() {
        let prose = "The old stone bridge crossed the river below the mill, where farmers brought grain every autumn morning.";
        assert_eq!(skip_reason(prose), None);
        assert_eq!(skip_reason("[Illustration: The mill at dawn, from a drawing by the author]"), Some("illustration caption"));
        assert_eq!(skip_reason("04:018:016 And those that are to be redeemed from a month old shalt thou redeem"), Some("verse-numbered line"));
        assert_eq!(skip_reason("THE HISTORY OF THE NORMAN CONQUEST"), Some("title or author line"));
        assert_eq!(skip_reason("By John Smith, Professor of History"), Some("title or author line"));
        assert_eq!(skip_reason("Abbey, 12, 45; Abbot, 7, 88, 91; Acre, 3"), Some("front or back matter"));
        assert_eq!(skip_reason("Produced by the Online Distributed Proofreading Team"), Some("front or back matter"));
        assert_eq!(skip_reason("He went home at last."), Some("fewer than 8 content words"));
    }
}
