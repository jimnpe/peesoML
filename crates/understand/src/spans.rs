//! Which stretches of a line could name the thing it is about, when the grammar couldn't tell.

use crate::question::CUES;
use crate::text::words;

/// Whether a word is probably part of how it is asked: an adverb, or one letter away from a
/// word of the grammar ("wat", "plaes").
pub fn hazy(word: &str) -> bool {
    adverb(word) || slip(word)
}

/// A word like "exactly": part of how it is asked.
pub fn adverb(word: &str) -> bool {
    word.len() > 4 && word.ends_with("ly")
}

/// One letter away from a word of the grammar. A name can be too ("buick", one from "quick"), so
/// whoever knows names asks them first.
pub fn slip(word: &str) -> bool {
    let near = |cue: &str| {
        let (a, b) = if cue.len() > word.len() { (cue, word) } else { (word, cue) };
        let start = a.bytes().zip(b.bytes()).take_while(|(x, y)| x == y).count();
        let (a, b) = (&a.as_bytes()[start..], &b.as_bytes()[start..]);
        match a.len() - b.len() {
            0 => a.get(1..) == b.get(1..) || (a.len() > 1 && a[0] == b[1] && a[1] == b[0] && a[2..] == b[2..]),
            1 => a[1..] == *b,
            _ => false,
        }
    };
    word.len() > 2 && CUES.iter().any(|c| c.len() > 3 && near(c))
}

/// Whether a word belongs to how something is asked, not to what is asked about.
pub fn said_around(word: &str) -> bool {
    CUES.contains(word) || hazy(word) || ["a", "an", "the", "some", "any", "in", "of", "and"].contains(&word)
}

/// Whether a word is exactly one the grammar uses, or an adverb.
pub fn is_cue(word: &str) -> bool {
    CUES.contains(word) || word.ends_with("ly") || ["a", "an", "the", "some", "any", "in", "of", "and"].contains(&word)
}

/// The stretches of a line that could name a concept, longest first: up to four words, none
/// of them one the grammar uses.
pub fn spans(line: &str) -> Vec<String> {
    let w = words(line);
    let mut out: Vec<String> = Vec::new();
    for n in (1..=4).rev() {
        for s in w.windows(n).filter(|s| s.iter().all(|x| !CUES.contains(x.as_str()))) {
            let s = s.join(" ");
            if !out.contains(&s) {
                out.push(s);
            }
        }
    }
    out
}
