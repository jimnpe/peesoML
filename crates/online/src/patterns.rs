//! Fact extraction v1: fixed pattern rules over sentences, no model. Each rule finds a cue
//! ("causes", "can cause", "is caused by", "requires"/"needs", "is a/an", "is used for/to",
//! "if …, (then) …") and takes the words on either side up to a clause boundary as the two
//! spans; `concepts` then maps the spans to concepts. A negation just before the cue drops it.

use storage_mmap::Relation;

/// A rule hit before concept mapping: subject span, relation, object span (words as written).
#[derive(Clone, Debug, PartialEq)]
pub struct RawFact {
    pub x: Vec<String>,
    pub relation: Relation,
    pub y: Vec<String>,
    pub rule: &'static str,
}

/// Longest span taken on either side of a cue.
pub const SPAN: usize = 6;

const CLAUSE: &[&str] = &[
    "and", "or", "but", "which", "that", "who", "whom", "whose", "when", "while", "because", "so", "although", "though", "if", "then",
    "as", "since", "where", "also", "however", "unless", "whether", "it", "this", "they", "these", "those", "there", "what", "how",
];
/// Words that end the object span (its head comes before them).
const AFTER: &[&str] = &["of", "in", "on", "at", "by", "with", "from", "for", "to", "into", "during", "under", "over", "through", "via", "than", "until", "without", "within", "before", "after"];
const NEG: &[&str] = &["not", "never", "no", "rarely", "seldom", "cannot", "can't", "doesn't", "don't", "isn't", "aren't", "won't"];
const BE: &[&str] = &["is", "are", "was", "were"];
const MODAL: &[&str] = &["can", "may", "might", "could", "will", "often", "usually", "sometimes", "typically", "commonly"];

/// Sentences of a text: lines, split again at ". ", "? " and "! ".
pub fn sentences(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in text.lines() {
        let mut cur = String::new();
        let chars: Vec<char> = line.chars().collect();
        for (i, &c) in chars.iter().enumerate() {
            cur.push(c);
            if matches!(c, '.' | '?' | '!') && chars.get(i + 1).is_none_or(|n| n.is_whitespace()) {
                out.push(std::mem::take(&mut cur));
            }
        }
        out.push(cur);
    }
    out.into_iter().map(|s| s.trim().to_string()).filter(|s| s.split_whitespace().count() >= 3).collect()
}

/// Words and punctuation marks, in order (a word keeps inner `-`, `.`, `/`, `+`, `'`).
pub fn tokens(sentence: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let chars: Vec<char> = sentence.chars().collect();
    for (i, &c) in chars.iter().enumerate() {
        let inner = matches!(c, '-' | '.' | '/' | '+' | '\'') && !cur.is_empty() && chars.get(i + 1).is_some_and(|n| n.is_alphanumeric());
        if c.is_alphanumeric() || inner {
            cur.push(c);
            continue;
        }
        if !cur.is_empty() {
            out.push(std::mem::take(&mut cur));
        }
        if !c.is_whitespace() {
            out.push(c.to_string());
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

fn is_word(t: &str) -> bool {
    t.chars().next().is_some_and(char::is_alphanumeric)
}

/// Words before `end`, back to a clause boundary.
fn left(t: &[String], low: &[String], end: usize) -> Vec<String> {
    let mut start = end;
    while start > 0 && end - start < SPAN && is_word(&t[start - 1]) && !CLAUSE.contains(&low[start - 1].as_str()) && !AFTER.contains(&low[start - 1].as_str()) {
        start -= 1;
    }
    t[start..end].to_vec()
}

/// Words from `start`, up to a clause boundary or a preposition.
fn right(t: &[String], low: &[String], start: usize) -> Vec<String> {
    let mut end = start;
    while end < t.len() && end - start < SPAN && is_word(&t[end]) && !CLAUSE.contains(&low[end].as_str()) && !(end > start && AFTER.contains(&low[end].as_str())) {
        end += 1;
    }
    t[start..end].to_vec()
}

/// Every rule hit in one sentence.
pub fn raw_facts(sentence: &str) -> Vec<RawFact> {
    let t = tokens(sentence);
    let low: Vec<String> = t.iter().map(|w| w.to_lowercase()).collect();
    let w = |i: usize| low.get(i).map_or("", String::as_str);
    let negated = |i: usize| i > 0 && NEG.contains(&w(i - 1));
    let mut out = Vec::new();
    let mut push = |x: Vec<String>, relation, y: Vec<String>, rule| {
        if !x.is_empty() && !y.is_empty() {
            out.push(RawFact { x, relation, y, rule });
        }
    };
    for i in 0..t.len() {
        match w(i) {
            "if" if i == 0 || !is_word(&t[i - 1]) => {
                if let Some(comma) = (i + 1..t.len()).find(|&j| t[j] == ",") {
                    let x = t[i + 1..comma].iter().rev().take(SPAN).rev().cloned().collect::<Vec<_>>();
                    let y_start = if w(comma + 1) == "then" { comma + 2 } else { comma + 1 };
                    push(x, Relation::Causes, right(&t, &low, y_start), "if X, (then) Y");
                }
            }
            "causes" if !negated(i) => push(left(&t, &low, i), Relation::Causes, right(&t, &low, i + 1), "X causes Y"),
            "cause" if i > 0 && MODAL.contains(&w(i - 1)) && !negated(i - 1) => {
                push(left(&t, &low, i - 1), Relation::Causes, right(&t, &low, i + 1), "X can cause Y")
            }
            "caused" if w(i + 1) == "by" && i > 0 && (BE.contains(&w(i - 1)) || w(i - 1) == "be") => {
                let verb = if w(i - 1) == "be" && i > 1 && MODAL.contains(&w(i - 2)) { i - 2 } else { i - 1 };
                if !negated(verb) {
                    push(right(&t, &low, i + 2), Relation::Causes, left(&t, &low, verb), "X is caused by Y");
                }
            }
            "requires" | "needs" | "require" | "need" if !negated(i) && w(i + 1) != "to" && w(i + 1) != "not" => {
                push(left(&t, &low, i), Relation::HasPrerequisite, right(&t, &low, i + 1), "X requires/needs Y")
            }
            "is" if matches!(w(i + 1), "a" | "an") && !negated(i) => push(left(&t, &low, i), Relation::IsA, right(&t, &low, i + 2), "X is a/an Y"),
            "used" if i > 0 && BE.contains(&w(i - 1)) && matches!(w(i + 1), "for" | "to") && !negated(i - 1) => {
                push(left(&t, &low, i - 1), Relation::UsedFor, right(&t, &low, i + 2), "X is used for/to Y")
            }
            _ => {}
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one(s: &str) -> (String, Relation, String) {
        let f = raw_facts(s);
        assert_eq!(f.len(), 1, "{s}: {f:?}");
        (f[0].x.join(" "), f[0].relation, f[0].y.join(" "))
    }

    #[test]
    fn rules() {
        assert_eq!(one("Overheating causes data loss on the disk."), ("Overheating".into(), Relation::Causes, "data loss".into()));
        assert_eq!(one("A failing fan can cause overheating."), ("A failing fan".into(), Relation::Causes, "overheating".into()));
        assert_eq!(one("Packet loss is caused by interference."), ("interference".into(), Relation::Causes, "Packet loss".into()));
        assert_eq!(one("Booting requires a bootloader."), ("Booting".into(), Relation::HasPrerequisite, "a bootloader".into()));
        assert_eq!(one("Btrfs is a copy-on-write file system for Linux."), ("Btrfs".into(), Relation::IsA, "copy-on-write file system".into()));
        assert_eq!(one("A swap file is used to extend memory."), ("A swap file".into(), Relation::UsedFor, "extend memory".into()));
        assert_eq!(one("If the disk is full, then the system freezes."), ("the disk is full".into(), Relation::Causes, "the system freezes".into()));
        assert!(raw_facts("Rain does not cause fires. Btrfs is not a toy. It needs to be fast.").is_empty());
        assert_eq!(sentences("One two three. Four five six!\nSeven eight nine"), ["One two three.", "Four five six!", "Seven eight nine"]);
    }
}
