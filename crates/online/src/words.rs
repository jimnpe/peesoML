//! Word classes for the concept rules: whether a word is mainly a noun, verb, adjective or
//! adverb, from WordNet 3.0's sense counts (no model). A word's class is the one whose senses
//! were tagged most often in WordNet's semantic concordance (`index.sense`'s tag counts); a
//! tie goes to the class with more senses, then to the noun. Words WordNet doesn't know
//! (btrfs, systemd, ssds) count as nouns unless they are filler words.

use std::collections::HashMap;
use std::io;
use std::path::Path;

use wonder::encode::lemma::lemma_candidates;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Class {
    Noun,
    Verb,
    Adjective,
    Adverb,
    /// Not in WordNet.
    Unknown,
}

/// Function words that never head a concept phrase: pronouns, determiners, modals,
/// conjunctions, abbreviations and sentence adverbs.
pub const FILLER: &[&str] = &[
    "a", "an", "the", "this", "that", "these", "those", "it", "its", "they", "them", "their", "some", "any", "many", "most", "more", "much",
    "such", "other", "each", "every", "all", "both", "one", "two", "three", "few", "several", "same", "own", "can", "may", "might", "could",
    "will", "would", "shall", "should", "must", "be", "is", "are", "was", "were", "been", "being", "has", "have", "had", "do", "does", "did",
    "also", "often", "usually", "typically", "generally", "very", "only", "just", "even", "still", "already", "yet", "not", "you", "your",
    "we", "our", "us", "i", "he", "she", "his", "her", "him", "who", "which", "what", "here", "there", "below", "above", "now", "then",
    "so", "thus", "hence", "therefore", "however", "instead", "otherwise", "rather", "quite", "too", "really", "simply", "else", "etc",
    "e.g", "i.e", "eg", "ie", "vs", "via", "per", "first", "second", "third", "next", "last", "used", "use", "using", "able", "like",
];

#[derive(Default)]
pub struct WordClasses {
    class: HashMap<String, Class>,
}

fn class_of(code: &str) -> Option<Class> {
    match code {
        "n" => Some(Class::Noun),
        "v" => Some(Class::Verb),
        "a" => Some(Class::Adjective),
        "r" => Some(Class::Adverb),
        _ => None,
    }
}

impl WordClasses {
    /// Reads `word<TAB>class` lines (class n, v, a or r), as `build_from_wordnet` writes them.
    pub fn from_tsv(text: &str) -> Self {
        let class = text.lines().filter_map(|l| l.split_once('\t')).filter_map(|(w, c)| Some((w.to_string(), class_of(c)?))).collect();
        Self { class }
    }

    pub fn load(path: &Path) -> io::Result<Self> {
        Ok(Self::from_tsv(&std::fs::read_to_string(path)?))
    }

    /// The word's class; an inflected form takes its lemma's class (-s keeps it, -ed and -ing
    /// make it a verb form when the lemma is a verb).
    pub fn class(&self, word: &str) -> Class {
        let w = word.to_lowercase();
        if let Some(&c) = self.class.get(&w) {
            return c;
        }
        for lemma in lemma_candidates(&w) {
            if let Some(&c) = self.class.get(&lemma) {
                return c;
            }
        }
        Class::Unknown
    }

    /// Can the word be the head of a noun phrase (a concept's last word)?
    pub fn noun_head(&self, word: &str) -> bool {
        let w = word.to_lowercase();
        !FILLER.contains(&w.as_str()) && w.chars().any(char::is_alphabetic) && matches!(self.class(&w), Class::Noun | Class::Unknown)
    }

    /// Can the word sit inside a noun phrase (a modifier or the head)?
    pub fn in_phrase(&self, word: &str) -> bool {
        let w = word.to_lowercase();
        !FILLER.contains(&w.as_str()) && !matches!(self.class(&w), Class::Verb | Class::Adverb)
    }
}

/// `word<TAB>class` for every single-word lemma in a WordNet 3.0 dict directory.
pub fn build_from_wordnet(dir: &Path) -> io::Result<String> {
    // (tag count, senses) per class: n, v, a (adjective and satellite), r.
    let mut counts: HashMap<String, [(u64, u32); 4]> = HashMap::new();
    for line in std::fs::read_to_string(dir.join("index.sense"))?.lines() {
        let mut cols = line.split(' ');
        let (Some(key), Some(tag)) = (cols.next(), cols.nth(2)) else { continue };
        let Some((lemma, rest)) = key.split_once('%') else { continue };
        if lemma.contains('_') {
            continue;
        }
        let slot = match rest.chars().next() {
            Some('1') => 0,
            Some('2') => 1,
            Some('3' | '5') => 2,
            Some('4') => 3,
            _ => continue,
        };
        let e = &mut counts.entry(lemma.to_string()).or_default()[slot];
        e.0 += tag.parse::<u64>().unwrap_or(0);
        e.1 += 1;
    }
    let mut words: Vec<(String, char)> = counts
        .into_iter()
        .map(|(w, c)| {
            // Highest tag count, then most senses, then the earlier class (noun first).
            let best = (0..4).max_by(|&a, &b| c[a].cmp(&c[b]).then(b.cmp(&a))).unwrap_or(0);
            (w, ['n', 'v', 'a', 'r'][best])
        })
        .collect();
    words.sort();
    Ok(words.into_iter().map(|(w, c)| format!("{w}\t{c}\n")).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classes() {
        let w = WordClasses::from_tsv("modern\ta\nsystem\tn\nspecify\tv\npacket\tn\ntherefore\tr\n");
        assert!(w.noun_head("system") && w.noun_head("packets") && w.noun_head("btrfs"));
        assert!(!w.noun_head("modern") && !w.noun_head("specify") && !w.noun_head("will") && !w.noun_head("therefore"));
        assert!(w.in_phrase("modern") && !w.in_phrase("specified") && !w.in_phrase("etc"));
    }
}
