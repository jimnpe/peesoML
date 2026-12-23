//! How often each word is written in Simple English Wikipedia, and how often right after
//! "a" or "an": the evidence for mass nouns ("water", "barley": almost never "a water") that
//! ConceptNet's own sentences can't give (they leave the article out of most names).

use std::collections::HashMap;
use std::io::{self, BufRead, BufReader};
use std::path::Path;
use std::process::{Command, Stdio};

/// word → (times written, times right after "a"/"an").
pub type Usage = HashMap<String, (u32, u32)>;

/// Words seen fewer times than this say nothing either way.
pub const MIN_SEEN: u32 = 20;

/// Counts every lower-case word of the dump (read through `bzcat`); words seen fewer than 3
/// times are dropped.
pub fn count(path: &Path) -> io::Result<Usage> {
    let mut child = Command::new("bzcat").arg(path).stdout(Stdio::piped()).spawn()?;
    let stdout = child.stdout.take().ok_or_else(|| io::Error::other("bzcat: no stdout"))?;
    let mut u = Usage::new();
    let mut after_article = false;
    let mut line = String::new();
    let mut r = BufReader::new(stdout);
    while r.read_line(&mut line)? > 0 {
        // Template, table and tag lines ("| name = …", "{{Infobox", "<ref") are markup.
        if !line.trim_start().starts_with(['|', '{', '!', '<', '}']) {
            count_line(&mut u, &line, &mut after_article);
        }
        line.clear();
    }
    child.wait()?;
    u.retain(|_, (n, _)| *n >= 3);
    Ok(u)
}

fn count_line(u: &mut Usage, line: &str, after_article: &mut bool) {
    for w in line.split(|c: char| !c.is_ascii_alphabetic()).filter(|w| !w.is_empty()) {
        let w = w.to_ascii_lowercase();
        let e = u.entry(w.clone()).or_default();
        e.0 += 1;
        if *after_article {
            e.1 += 1;
        }
        *after_article = w == "a" || w == "an";
    }
}

/// A mass noun by usage: seen at least [`MIN_SEEN`] times, under 2% of them right after
/// "a"/"an", and its plural (`plural`) written less than a tenth as often. `None` with too
/// little evidence. The grammar also needs WordNet not to call it a person, animal,
/// artifact, group or place ("an actress" is mostly "an American actress").
pub fn mass(u: &Usage, word: &str, plural: &str) -> Option<bool> {
    let &(n, a) = u.get(word)?;
    if n < MIN_SEEN {
        return None;
    }
    let pl = u.get(plural).map_or(0, |x| x.0);
    Some(a * 50 < n && pl * 10 < n)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_articles() {
        let mut u = Usage::new();
        let mut after = false;
        for _ in 0..30 {
            count_line(&mut u, "water flows. a dog barks; dogs bark.", &mut after);
        }
        assert_eq!(mass(&u, "water", "waters"), Some(true));
        assert_eq!(mass(&u, "dog", "dogs"), Some(false));
        assert_eq!(mass(&u, "cat", "cats"), None);
    }
}
