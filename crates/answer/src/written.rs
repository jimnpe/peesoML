//! Names in a reply written as names: in the capitals the question typed them with ("Largest city
//! in North Dakota"), and with no "a" before one ("… is Fargo", not "is a fargo").

use understand::text::normalise;

use crate::Answerer;

/// Whether `c` ends a word.
fn edge(c: Option<char>) -> bool {
    c.is_none_or(|c| !c.is_alphanumeric())
}

/// `text` with every whole-word match of `name` (case ignored) written as `name`.
fn written_as(text: &str, name: &str) -> String {
    let (low, want) = (text.to_lowercase(), name.to_lowercase());
    // Only where lower case keeps the byte positions (plain letters).
    if low.len() != text.len() || want.is_empty() {
        return text.to_string();
    }
    let mut out = String::new();
    let mut at = 0;
    while let Some(i) = low[at..].find(&want).map(|i| i + at) {
        // Not inside a link.
        let link = text[..i].rsplit(char::is_whitespace).next().is_some_and(|w| w.contains("://"));
        let whole = !link && edge(text[..i].chars().next_back()) && edge(text[i + want.len()..].chars().next());
        out.push_str(&text[at..i]);
        out.push_str(if whole { name } else { &text[i..i + want.len()] });
        at = i + want.len();
    }
    out.push_str(&text[at..]);
    out
}

impl Answerer {
    /// The reply with the names written as names. `typed`: the question as typed.
    pub(crate) fn names_written(&self, typed: &str, text: &str) -> String {
        let mut text = text.to_string();
        for name in crate::research::capitalised(typed) {
            text = written_as(&text, &name);
        }
        self.no_article_for_names(&self.known_names(&text))
    }

    /// Whether a dictionary has `phrase` as an ordinary word, in small letters.
    fn is_common(&self, phrase: &str) -> bool {
        self.knowledge.dictionaries.iter().any(|d| d.exact(phrase).iter().any(|s| s.pos != "name" && s.word.chars().all(|c| !c.is_uppercase())))
    }

    /// Names the records know, written in small letters by a source ("rome is in italy"), in
    /// their own capitals; never an ordinary word.
    fn known_names(&self, text: &str) -> String {
        let words: Vec<&str> = text.split(' ').collect();
        let bare = |w: &str| w.trim_matches(|c: char| !c.is_alphanumeric()).to_string();
        let mut out = text.to_string();
        for n in (1..=3).rev() {
            for run in words.windows(n) {
                let phrase = run.iter().map(|w| bare(w)).collect::<Vec<_>>().join(" ");
                // "capital of france" is no name of its own, though a record may be called so.
                let joined = phrase.split(' ').any(crate::research::is_small);
                if phrase.is_empty() || joined || phrase.contains("://") || phrase.chars().any(|c| c.is_uppercase() || !(c.is_alphabetic() || c == ' ')) || self.is_common(&phrase) {
                    continue;
                }
                if let Some(name) = self.known_name(&phrase).filter(|k| k.chars().any(char::is_uppercase) && k.to_lowercase() == phrase) {
                    out = written_as(&out, &name);
                }
            }
        }
        out
    }

    /// "is a fargo" → "is Fargo", when the records know it by a name with capitals and no
    /// dictionary has it as an ordinary word.
    fn no_article_for_names(&self, text: &str) -> String {
        let mut out = text.to_string();
        for article in [" is a ", " is an ", " are a ", " was a ", " was an "] {
            let Some(at) = out.find(article) else { continue };
            let rest = &out[at + article.len()..];
            let end = rest.find(['.', ',', ';', '!', '?']).unwrap_or(rest.len());
            let end = rest[..end].find(" and ").unwrap_or(end);
            let phrase = rest[..end].to_string();
            let common = || self.is_common(&phrase);
            let Some(name) = self.known_name(&normalise(&phrase)).filter(|n| n.chars().any(char::is_uppercase) && normalise(n) == normalise(&phrase)) else { continue };
            if common() {
                continue;
            }
            let verb = article.trim_start().split(' ').next().unwrap_or("is");
            out = format!("{} {verb} {name}{}", &out[..at], &rest[end..]);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_keep_their_capitals() {
        assert_eq!(written_as("Largest city in north dakota is a fargo.", "North Dakota"), "Largest city in North Dakota is a fargo.");
        assert_eq!(written_as("Indiana is in india.", "India"), "Indiana is in India.");
        assert_eq!(written_as("(https://x.org/wiki/india)", "India"), "(https://x.org/wiki/india)");
    }
}
