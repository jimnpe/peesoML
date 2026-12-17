//! Matching a paragraph's words to concepts.
//!
//! Runs of content words are tried longest-first: a 3- or 2-word concept matches only when
//! its whole name appears in the text; a single word matches only a single-word concept.
//! A word with no exact concept is, in order: a name token (capitalized mid-sentence; kept
//! apart, never fuzzy-matched, not part of the concept bag), a dictionary form from the
//! lemmatizer, or a strict fuzzy match. `match_paragraph_legacy` keeps the Phase 2 matcher
//! for before/after comparisons.

use super::lemma::{self, lemma_candidates};
use super::memory::ConceptMemory;
use super::tokens::{self, Token};

/// How a run of content words was matched to a concept.
#[derive(Clone, Debug, PartialEq)]
pub enum MatchKind {
    /// Exact multi-word concept name (2 or 3 words).
    Phrase,
    /// Exact single word.
    Exact,
    /// A dictionary form of the word (irregular table or suffix rule) is a concept.
    Lemma,
    /// Closest single-word concept by trigram similarity, within the fuzzy rules.
    Fuzzy,
}

/// One concept match inside a paragraph: the surface words it covers and how it matched.
#[derive(Clone, Debug, PartialEq)]
pub struct ConceptMatch {
    pub surface: String,
    pub words: usize,
    pub concept: u64,
    pub kind: MatchKind,
}

/// Every content word of the paragraph, and what became of it, in order.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ParagraphMatches {
    pub content_words: usize,
    pub unmatched: Vec<String>,
    /// Capitalized mid-sentence words with no exact concept (likely names).
    pub names: Vec<String>,
    pub matches: Vec<ConceptMatch>,
}

impl ParagraphMatches {
    /// Share of content words covered by a concept match.
    pub fn match_rate(&self) -> f32 {
        if self.content_words == 0 {
            return 0.0;
        }
        let covered: usize = self.matches.iter().map(|m| m.words).sum();
        covered as f32 / self.content_words as f32
    }
}

fn phrase_at(memory: &ConceptMemory, run: &[Token], i: usize) -> Option<(u64, usize)> {
    (2..=3).rev().find_map(|n| {
        let words: Vec<&str> = run.get(i..i + n)?.iter().map(|t| t.word.as_str()).collect();
        memory.exact(&words.join(" ")).map(|id| (id, n))
    })
}

/// The lemma concept for `word`: an irregular form's entry if it is a concept, otherwise
/// the silent-e form after a consonant-vowel-consonant stem, otherwise the suffix-rule
/// candidate with the most graph edges ("changed" is "change", not the rarely linked "chang").
fn lemma_of(memory: &ConceptMemory, word: &str) -> Option<u64> {
    let candidates = lemma_candidates(word);
    if let Some(id) = lemma::irregular(word).and_then(|w| memory.exact(w)) {
        return Some(id);
    }
    // Consonant-vowel-consonant stem: the silent-e form wins when it exists ("dined" is
    // "dine", not "din"); see `lemma::silent_e_form`.
    if let Some(id) = lemma::silent_e_form(word).and_then(|w| memory.exact(&w)) {
        return Some(id);
    }
    candidates
        .iter()
        .filter_map(|w| memory.exact(w))
        .enumerate()
        .max_by_key(|(order, id)| (memory.degree(*id), std::cmp::Reverse(*order)))
        .map(|(_, id)| id)
}

pub fn match_paragraph(memory: &mut ConceptMemory, text: &str) -> ParagraphMatches {
    let mut out = ParagraphMatches::default();
    for run in tokens::content_runs(text) {
        out.content_words += run.len();
        let mut i = 0;
        while i < run.len() {
            if let Some((concept, n)) = phrase_at(memory, &run, i) {
                let surface = run[i..i + n].iter().map(|t| t.word.as_str()).collect::<Vec<_>>().join(" ");
                out.matches.push(ConceptMatch { surface, words: n, concept, kind: MatchKind::Phrase });
                i += n;
                continue;
            }
            let t = &run[i];
            let word = t.word.as_str();
            let found = if let Some(id) = memory.exact(word) {
                Some((id, MatchKind::Exact))
            } else if t.capitalized && !t.sentence_start {
                out.names.push(word.to_string());
                i += 1;
                continue;
            } else if let Some(id) = lemma_of(memory, word) {
                Some((id, MatchKind::Lemma))
            } else {
                (word.chars().count() >= 4).then(|| memory.fuzzy(word)).flatten().map(|id| (id, MatchKind::Fuzzy))
            };
            match found {
                Some((concept, kind)) => out.matches.push(ConceptMatch { surface: word.to_string(), words: 1, concept, kind }),
                None => out.unmatched.push(word.to_string()),
            }
            i += 1;
        }
    }
    out
}

/// The Phase 2 matcher, unchanged in behaviour (use with `ConceptMemory::open_legacy`).
pub fn match_paragraph_legacy(memory: &mut ConceptMemory, text: &str) -> ParagraphMatches {
    let mut out = ParagraphMatches::default();
    for run in tokens::content_runs(text) {
        out.content_words += run.len();
        let mut i = 0;
        while i < run.len() {
            let found = match phrase_at(memory, &run, i) {
                Some((id, n)) => Some((id, n, MatchKind::Phrase)),
                None => {
                    let word = &run[i].word;
                    memory
                        .exact(word)
                        .map(|id| (id, 1, MatchKind::Exact))
                        .or_else(|| {
                            tokens::singular_variants(word).iter().find_map(|w| memory.exact(w)).map(|id| (id, 1, MatchKind::Lemma))
                        })
                        .or_else(|| (word.chars().count() >= 4).then(|| memory.fuzzy(word)).flatten().map(|id| (id, 1, MatchKind::Fuzzy)))
                }
            };
            match found {
                Some((concept, n, kind)) => {
                    let surface = run[i..i + n].iter().map(|t| t.word.as_str()).collect::<Vec<_>>().join(" ");
                    out.matches.push(ConceptMatch { surface, words: n, concept, kind });
                    i += n;
                }
                None => {
                    out.unmatched.push(run[i].word.clone());
                    i += 1;
                }
            }
        }
    }
    out
}
