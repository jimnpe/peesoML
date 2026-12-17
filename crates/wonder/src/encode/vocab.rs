//! Typo- and spelling-tolerant word lookup using codec-lang's 3-character n-gram matcher.
//!
//! The vocabulary comes from the `.lang` sidecars of the concept images (ConceptNet writes
//! one `bind "word" -> "word"` line per word). A small inverted index from trigram to word
//! narrows the candidates, then codec-lang's trigram hypervectors decide: the best candidate
//! at or above the threshold wins, exactly like `LangRulePack`'s fuzzy fallback, without
//! re-encoding the whole vocabulary for every unknown word.

use std::collections::HashMap;
use std::io;
use std::path::Path;

use codec_lang::{LangRulePack, encode_trigrams, extract_trigrams};

/// Most candidates verified with hypervectors per lookup.
const MAX_CANDIDATES: usize = 32;

#[derive(Default)]
pub struct FuzzyVocab {
    /// Canonical word for each vocabulary entry.
    canonical: Vec<String>,
    keys: Vec<String>,
    postings: HashMap<String, Vec<u32>>,
}

impl FuzzyVocab {
    /// Loads bindings from each existing sidecar; missing sidecars are skipped.
    pub fn from_sidecars(paths: &[&Path]) -> io::Result<Self> {
        let mut vocab = Self::default();
        for path in paths {
            if !path.exists() {
                continue;
            }
            let pack = LangRulePack::from_file(path)?;
            let mut pairs: Vec<(String, String)> = pack.bindings.into_iter().collect();
            pairs.sort();
            for (key, canonical) in pairs {
                vocab.insert(key, canonical);
            }
        }
        Ok(vocab)
    }

    pub fn insert(&mut self, key: String, canonical: String) {
        if key.chars().count() < 4 {
            return;
        }
        let id = self.keys.len() as u32;
        for gram in extract_trigrams(&key) {
            let list = self.postings.entry(gram).or_default();
            if list.last() != Some(&id) {
                list.push(id);
            }
        }
        self.keys.push(key);
        self.canonical.push(canonical);
    }

    pub fn len(&self) -> usize {
        self.keys.len()
    }

    pub fn is_empty(&self) -> bool {
        self.keys.is_empty()
    }

    /// Canonical word whose trigram vector is most similar to `word`, if at least `threshold`.
    pub fn best_match(&self, word: &str, threshold: f32) -> Option<&str> {
        self.best_match_scored(word, threshold).map(|(w, _)| w)
    }

    /// Like `best_match`, with the trigram similarity of the winner.
    pub fn best_match_scored(&self, word: &str, threshold: f32) -> Option<(&str, f32)> {
        let grams = extract_trigrams(word);
        if grams.len() < 2 {
            return None;
        }
        let mut overlap: HashMap<u32, u16> = HashMap::new();
        for gram in &grams {
            for &id in self.postings.get(gram).map_or(&[][..], Vec::as_slice) {
                *overlap.entry(id).or_insert(0) += 1;
            }
        }
        let min_overlap = (grams.len() / 2).max(2) as u16;
        let mut candidates: Vec<(u16, u32)> =
            overlap.into_iter().filter(|(_, n)| *n >= min_overlap).map(|(id, n)| (n, id)).collect();
        candidates.sort_unstable_by(|a, b| b.cmp(a));
        candidates.truncate(MAX_CANDIDATES);

        let word_hv = encode_trigrams(word)?;
        let mut best: Option<(f32, u32)> = None;
        for (_, id) in candidates {
            let Some(hv) = encode_trigrams(&self.keys[id as usize]) else { continue };
            let sim = word_hv.similarity(&hv);
            if sim >= threshold && best.is_none_or(|(b, bid)| sim > b || (sim == b && id < bid)) {
                best = Some((sim, id));
            }
        }
        best.map(|(sim, id)| (self.canonical[id as usize].as_str(), sim))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_misspellings_and_inflections_but_not_strangers() {
        let mut v = FuzzyVocab::default();
        for w in ["pendulum", "lighthouse", "winter", "harbour"] {
            v.insert(w.to_string(), w.to_string());
        }
        assert_eq!(v.best_match("pendullum", 0.70), Some("pendulum"));
        assert_eq!(v.best_match("lighthouses", 0.70), Some("lighthouse"));
        assert_eq!(v.best_match("teacup", 0.70), None);
    }
}
