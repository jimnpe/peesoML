//! "What cars does X make?", "which phones do they sell?": a question that names a kind of thing
//! and asks which of that kind somebody or something has to do with. It is about that somebody,
//! never about the kind.

use crate::shape::strip_start;
use crate::text::words;

/// Words that put the question to somebody.
const DOING: [&str; 10] = ["do", "does", "did", "can", "could", "will", "would", "has", "have", "had"];
const OPENERS: [&str; 7] = ["and", "so", "ok", "okay", "but", "then", "also"];
/// The longest kind asked for: "what other kinds of car".
const KIND: usize = 4;

/// The words after "do", "does" …: who or what is asked about, then what they do. `None` when the
/// line asks no kind of thing ("what does a cow eat?" asks what, not which of a kind).
pub fn asked_about(line: &str) -> Option<Vec<String>> {
    let mut w = words(line);
    strip_start(&mut w, &OPENERS);
    let from = match w.first().map(String::as_str) {
        Some("what" | "which") => 1,
        Some("how") if w.get(1).is_some_and(|x| x == "many") => 2,
        _ => return None,
    };
    let at = w.iter().position(|x| DOING.contains(&x.as_str()))?;
    let kind = w.get(from..at)?;
    let be = |x: &String| ["is", "are", "was", "were"].contains(&x.as_str());
    (!kind.is_empty() && kind.len() <= KIND && !kind.iter().any(be) && w.len() > at + 2).then(|| w.split_off(at + 1))
}

/// "They" in "what cars do they make?": the word that stands for something said before.
pub fn pointed(line: &str) -> Option<String> {
    asked_about(line)?.into_iter().next().filter(|x| ["it", "they", "he", "she"].contains(&x.as_str()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_kind_is_asked_about_somebody() {
        let of = |l: &str| asked_about(l).map(|w| w.join(" "));
        assert_eq!(of("what boats does zorvat build?").as_deref(), Some("zorvat build"));
        assert_eq!(of("and which kind of lamp did Ada Blick design?").as_deref(), Some("ada blick design"));
        assert_eq!(of("how many songs has she written?").as_deref(), Some("she written"));
        for l in ["what does a cow eat?", "what do they do?", "what is a lamp?", "where does it live?", "how long does it take?", "what time is it?"] {
            assert_eq!(of(l), None, "{l}");
        }
        assert_eq!(pointed("which lamps do they sell?").as_deref(), Some("they"));
        assert_eq!(pointed("which lamps does zorvat sell?"), None);
    }
}
