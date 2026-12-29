//! The name a question is about and the way a reply writes it: a name a source has is no slip,
//! "what is X known for?" is about X, and a thing called what was typed comes before one that
//! only has it as a nickname.

use understand::research::title_case;
use understand::spans;
use understand::text::{normalise, words};

use crate::Answerer;

/// Prepositions a question can end on: "what is it known for?".
const STRANDED: [&str; 12] = ["for", "of", "in", "to", "at", "by", "with", "about", "from", "as", "on", "after"];

/// A name without what writing changes: accents, apostrophes, "&", a leading "the".
fn plain(name: &str) -> String {
    let low = name.to_lowercase().replace('&', " and ").replace(['\'', '’', '.'], "");
    let spaced: String = low.chars().map(|c| if c.is_alphanumeric() { c } else { ' ' }).collect();
    let mut w: Vec<&str> = spaced.split_whitespace().collect();
    if w.len() > 1 && w[0] == "the" {
        w.remove(0);
    }
    w.join(" ")
}

fn unaccented(name: &str) -> String {
    const MARKED: &str = "àáâãäåāăąçćčďèéêëēėęěìíîïīįłñńňòóôõöøōőřśşšťţùúûüūůűýÿźżž";
    const BARE: &str = "aaaaaaaaacccdeeeeeeeeiiiiiilnnnoooooooorsssttuuuuuuuyyzzz";
    name.chars().map(|c| MARKED.chars().position(|m| m == c).and_then(|i| BARE.chars().nth(i)).unwrap_or(c)).collect()
}

impl Answerer {
    /// What the records call `name`, and whether that is its own name: a thing written so comes
    /// first, then one written so but for accents, and only then one that has it as another name.
    fn called(&self, name: &str) -> Option<(String, bool)> {
        let typed = plain(name);
        let rank = |n: &str| match plain(n) {
            n if n == typed => 0,
            n if unaccented(&n) == unaccented(&typed) => 1,
            _ => 2,
        };
        let found = self.knowledge.almanacs.iter().flat_map(|a| a.find(name)).map(|(_, i)| i.name);
        found.min_by_key(|n| rank(n)).map(|n| {
            let own = rank(&n) < 2;
            (n, own)
        })
    }

    /// The item `name` is taken for: the best known one called so (see `called`).
    pub(crate) fn meant_item(&self, name: &str) -> Option<almanac::Item> {
        let called = self.known_name(name)?;
        self.knowledge.almanacs.iter().flat_map(|a| a.find(name)).map(|(_, i)| i).find(|i| i.name == called)
    }

    /// The name as the records know it ("Tate McRae"), when one of them has it.
    pub fn known_name(&self, name: &str) -> Option<String> {
        self.called(name).map(|(n, _)| n)
    }

    /// The name as a reply says it: as the records write it, else as typed when it has
    /// capitals, else with capitals unless the dictionary writes it in lower case. When the
    /// records have it only as another name of something, both: "Wien (Vienna)".
    pub fn shown_name(&self, name: &str, typed: &str) -> String {
        let as_typed = || {
            if typed.chars().any(char::is_uppercase) {
                return typed.to_string();
            }
            let common = self.knowledge.dictionaries.iter().any(|d| d.exact(name).iter().any(|s| s.word.chars().all(|c| !c.is_uppercase())));
            if common { typed.to_string() } else { title_case(typed) }
        };
        match self.called(name) {
            Some((n, true)) => n,
            Some((n, false)) => format!("{} ({n})", title_case(typed)),
            None => as_typed(),
        }
    }

    /// `x` without the words that belong to the question: "what is zorvat best known for?" asks
    /// about Zorvat, whatever was taken for the name. Only for a question with "is" that ends on
    /// a preposition, and never for a name a source has as a whole.
    pub(crate) fn without_predicate(&self, x: &str, line: &str) -> String {
        let line = words(&normalise(line));
        let mut x = words(x);
        let asks = line.iter().take(3).any(|w| ["is", "are", "was", "were"].contains(&w.as_str()));
        let Some(prep) = line.last().filter(|w| asks && line.len() > 3 && STRANDED.contains(&w.as_str())) else { return x.join(" ") };
        let before = &line[line.len() - 2];
        if x.last() == Some(prep) {
            x.pop();
        }
        let predicate = |w: &str| w.ends_with("ed") || self.knowledge.dictionaries.iter().any(|d| d.senses(w).iter().any(|s| s.pos.starts_with(['a', 'v'])));
        if x.len() > 1 && x.last() == Some(before) && predicate(before) && self.is_unknown(&x.join(" ")) {
            x.pop();
            while x.len() > 1 && x.last().is_some_and(|w| w.ends_with("ly") || ["best", "most", "well", "also"].contains(&w.as_str())) {
                x.pop();
            }
        }
        x.join(" ")
    }

    /// A word taken for part of how something is asked: an adverb, or a slip in a word of the
    /// grammar. A name or word a source has is neither a slip nor to be left out.
    pub(crate) fn mistyped(&self, w: &str) -> bool {
        spans::adverb(w) || spans::slip(w) && !self.is_word(w)
    }

    fn is_word(&self, w: &str) -> bool {
        !self.is_unknown(w) || self.knowledge.dictionaries.iter().any(|d| !d.exact(w).is_empty())
    }

    /// X in "what cars does X make?": the longest name a source has right after "does", or the
    /// words before the last one. `None` for "what cars can I buy?", where the kind is the thing.
    pub(crate) fn kind_subject(&self, line: &str) -> Option<String> {
        let mut w = understand::kind_asked::asked_about(line)?;
        if ["a", "an", "the", "some"].contains(&w.first()?.as_str()) {
            w.remove(0);
        }
        let nobody = ["i", "you", "we", "people", "someone", "somebody", "one", "there", "it", "they", "he", "she", "this", "that", "these", "those"];
        if w.len() < 2 || nobody.contains(&w[0].as_str()) {
            return None;
        }
        let known = (1..w.len()).rev().map(|n| w[..n].join(" ")).find(|x| self.is_word(x) && self.can_look_up(x));
        let cut = w[..w.len() - 1].iter().skip(1).position(|x| ["in", "on", "at", "for", "from", "with", "to", "of"].contains(&x.as_str())).map_or(w.len() - 1, |i| i + 1);
        known.or_else(|| Some(w[..cut].join(" ")).filter(|x| self.can_look_up(x)))
    }
}

#[cfg(test)]
mod tests {
    use super::{plain, unaccented};

    #[test]
    fn writing_a_name_another_way_is_still_its_name() {
        assert_eq!(plain("The Kinks"), "kinks");
        assert_eq!(plain("H&M"), "h and m");
        assert_eq!(plain("Lay’s"), "lays");
        assert_eq!(unaccented(&plain("Éder Brøndby")), "eder brondby");
    }
}
