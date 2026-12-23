//! Sentence shapes: a small pattern language over words.
//!
//! `what do|can you use {x} for` matches word by word. `a|b` is either word, `[a|b]` may be
//! left out, `{x}` and `{y}` take one to [`MAX_SLOT`] words. The first way that fits wins, with
//! the shortest slots tried first.

/// Most words a slot takes.
pub const MAX_SLOT: usize = 5;

/// Words that never stand inside a concept: a slot holding one has swallowed part of the
/// question, so the shape doesn't fit.
const NOT_IN_SLOT: [&str; 30] = [
    "what", "where", "when", "why", "who", "how", "which", "is", "are", "was", "were", "am", "do", "does", "did", "if",
    "i", "you", "me", "we", "can", "could", "would", "should", "will", "because", "about", "than", "there", "have",
];

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Slots {
    pub x: Vec<String>,
    pub y: Vec<String>,
}

/// One word, or one gap, of a shape.
enum Part<'a> {
    /// These words; may it be left out?
    Word(Vec<&'a str>, bool),
    X,
    Y,
}

/// A shape, split once.
pub struct Shape<'a>(Vec<Part<'a>>);

impl<'a> Shape<'a> {
    pub fn new(text: &'a str) -> Self {
        let part = |p: &'a str| match p {
            "{x}" => Part::X,
            "{y}" => Part::Y,
            p => match p.strip_prefix('[').and_then(|p| p.strip_suffix(']')) {
                Some(inner) => Part::Word(inner.split('|').collect(), true),
                None => Part::Word(p.split('|').collect(), false),
            },
        };
        Self(text.split(' ').map(part).collect())
    }

    /// Whether `words` fit from start to end, and what the slots hold.
    pub fn fit(&self, words: &[String]) -> Option<Slots> {
        let mut slots = Slots::default();
        walk(&self.0, words, &mut slots).then_some(slots)
    }
}

/// [`Shape::fit`] for a shape used once. Most fail on their first word, before being split.
pub fn fit(shape: &str, words: &[String]) -> Option<Slots> {
    let start = shape.split(' ').next().unwrap_or("");
    if !start.starts_with(['[', '{']) && !words.first().is_some_and(|w| start.split('|').any(|c| c == w)) {
        return None;
    }
    Shape::new(shape).fit(words)
}

fn walk(parts: &[Part], words: &[String], slots: &mut Slots) -> bool {
    let Some((part, rest)) = parts.split_first() else { return words.is_empty() };
    let Part::Word(choices, optional) = part else {
        for n in 1..=words.len().min(MAX_SLOT) {
            if NOT_IN_SLOT.contains(&words[n - 1].as_str()) {
                return false;
            }
            if walk(rest, &words[n..], slots) {
                let slot = if matches!(part, Part::X) { &mut slots.x } else { &mut slots.y };
                *slot = words[..n].to_vec();
                return true;
            }
        }
        return false;
    };
    let taken = words.first().is_some_and(|w| choices.iter().any(|c| c == w));
    (taken && walk(rest, &words[1..], slots)) || (*optional && walk(rest, words, slots))
}

/// Drops the longest of `phrases` the words start with, as often as one fits. Returns whether
/// anything was dropped. A phrase is never the whole line.
pub fn strip_start(words: &mut Vec<String>, phrases: &[&str]) -> bool {
    let mut any = false;
    while let Some(n) = longest(phrases, words.len(), |p, i, n| words[i] == *p && n < words.len()) {
        words.drain(..n);
        any = true;
    }
    any
}

/// As [`strip_start`], at the end of the line.
pub fn strip_end(words: &mut Vec<String>, phrases: &[&str]) -> bool {
    let mut any = false;
    while let Some(n) = longest(phrases, words.len(), |p, i, n| words[words.len() - n + i] == *p && n < words.len()) {
        words.truncate(words.len() - n);
        any = true;
    }
    any
}

fn longest(phrases: &[&str], have: usize, fits: impl Fn(&&str, usize, usize) -> bool) -> Option<usize> {
    phrases
        .iter()
        .filter_map(|p| {
            let n = p.split(' ').count();
            (n <= have && p.split(' ').enumerate().all(|(i, w)| fits(&w, i, n))).then_some(n)
        })
        .max()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(s: &str) -> Vec<String> {
        s.split(' ').map(str::to_string).collect()
    }

    #[test]
    fn shapes_fit_whole_lines() {
        let s = fit("what do|can you use {x} for", &w("what can you use a big hammer for")).unwrap();
        assert_eq!(s.x, w("a big hammer"));
        assert!(fit("what do|can you use {x} for", &w("what can you use a hammer for today")).is_none());
        assert!(fit("where [else] is {x}", &w("where is bread")).is_some());
        assert!(fit("tell me about {x}", &w("tell me about what is bread")).is_none(), "a slot never holds a question");
        let s = fit("how is {x} like {y}", &w("how is a cat like a dog")).unwrap();
        assert_eq!((s.x, s.y), (w("a cat"), w("a dog")));
    }

    #[test]
    fn strips_phrases_but_not_the_whole_line() {
        let mut v = w("hey so what is bread please");
        assert!(strip_start(&mut v, &["hey", "so"]) && strip_end(&mut v, &["please"]));
        assert_eq!(v, w("what is bread"));
        let mut v = w("so");
        assert!(!strip_start(&mut v, &["so"]));
    }
}
