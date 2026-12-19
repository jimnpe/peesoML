//! Maps a rule's word spans to concepts with the existing matcher and all its rules (exact
//! names, multiword phrases only whole, the lemmatizer, strict fuzzy matching, name tokens
//! kept out). Each side must be a noun phrase with a noun head (word classes from WordNet):
//! - the subject's head is the last word before the cue; a filler word, verb, adjective or
//!   adverb there drops the fact ("you will need …", "etc can cause …");
//! - the object's phrase runs from its first word (after an infinitive verb for "used to") to
//!   the first verb, adverb or filler word, and its head is the phrase's last noun; an object
//!   with no noun drops the fact ("is a modern …", "is used to specify …").
//!
//! The concept is the longest concept name in the phrase that ends at the head (up to 4
//! words; lemma on the last word), else the matcher's fuzzy rules on the head word alone.

use wonder::encode::lemma::lemma_candidates;
use wonder::encode::matcher::match_paragraph;
use wonder::encode::memory::ConceptMemory;

use crate::words::{FILLER, WordClasses};

/// Longest concept name tried inside a span, in words.
const MAX_WORDS: usize = 4;

/// Which side of the cue a span is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    /// Words before the cue; the head is the last word.
    Subject,
    /// Words after the cue.
    Object,
    /// Words after "used to": the first word is the infinitive verb and is skipped.
    AfterInfinitive,
}

fn exact_with_lemma(memory: &ConceptMemory, words: &[String]) -> Option<u64> {
    if let Some(id) = memory.exact(&words.join(" ")) {
        return Some(id);
    }
    let (last, head) = words.split_last()?;
    lemma_candidates(last).into_iter().find_map(|l| {
        let p = if head.is_empty() { l } else { format!("{} {l}", head.join(" ")) };
        memory.exact(&p)
    })
}

/// The noun phrase of a span and its head: (phrase start, head index), indexes into `words`.
fn phrase(words: &[String], classes: &WordClasses, side: Side) -> Option<(usize, usize)> {
    match side {
        Side::Subject => {
            let head = words.len().checked_sub(1)?;
            if !classes.noun_head(&words[head]) {
                return None;
            }
            let mut start = head;
            while start > 0 && classes.in_phrase(&words[start - 1]) {
                start -= 1;
            }
            Some((start, head))
        }
        Side::Object | Side::AfterInfinitive => {
            let mut start = usize::from(side == Side::AfterInfinitive);
            while start < words.len() && FILLER.contains(&words[start].as_str()) {
                start += 1; // determiners and other filler before the phrase
            }
            let mut end = start;
            while end < words.len() && classes.in_phrase(&words[end]) {
                end += 1;
            }
            let head = (start..end).rev().find(|&i| classes.noun_head(&words[i]))?;
            Some((start, head))
        }
    }
}

/// The concept a span names, as its exact name, or `None`.
pub fn concept(memory: &mut ConceptMemory, classes: &WordClasses, span: &[String], side: Side) -> Option<String> {
    let words: Vec<String> = span.iter().map(|w| w.to_lowercase()).collect();
    let (start, head) = phrase(&words, classes, side)?;
    let first = start.max((head + 1).saturating_sub(MAX_WORDS));
    let id = (first..=head).find_map(|s| exact_with_lemma(memory, &words[s..=head])).or_else(|| {
        // The matcher's further rules (fuzzy within its limits) on the head word; name tokens
        // are never used.
        let m = match_paragraph(memory, &words[head]);
        m.matches.first().map(|h| h.concept)
    })?;
    memory.name_of(id).map(str::to_string)
}
