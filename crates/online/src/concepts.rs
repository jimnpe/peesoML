//! Maps a rule's word spans to concepts with the existing matcher and all its rules (exact
//! names, multiword phrases only whole, the lemmatizer, strict fuzzy matching, name tokens
//! kept out): the longest concept name inside the span wins; between equals, the subject takes
//! the rightmost (English noun phrases end in their head) and the object the leftmost (it is
//! cut at the first preposition). A span with no concept gives no fact.

use wonder::encode::lemma::lemma_candidates;
use wonder::encode::matcher::match_paragraph;
use wonder::encode::memory::ConceptMemory;

/// Longest concept name tried inside a span, in words.
const MAX_WORDS: usize = 4;

const SKIP: &[&str] = &[
    "a", "an", "the", "this", "that", "these", "those", "it", "its", "they", "them", "their", "some", "any", "many", "most", "more", "much",
    "such", "other", "each", "every", "all", "both", "one", "can", "may", "be", "is", "are", "was", "were", "has", "have", "had", "do", "does",
    "also", "often", "usually", "very", "only", "just", "not", "you", "your", "we", "our", "i", "he", "she", "his", "her", "used", "use",
];

fn exact_with_lemma(memory: &ConceptMemory, words: &[String]) -> Option<u64> {
    let phrase = words.join(" ");
    if let Some(id) = memory.exact(&phrase) {
        return Some(id);
    }
    let (last, head) = words.split_last()?;
    lemma_candidates(last).into_iter().find_map(|l| {
        let p = if head.is_empty() { l } else { format!("{} {l}", head.join(" ")) };
        memory.exact(&p)
    })
}

/// The concept a span names, as its exact name, or `None`.
pub fn concept(memory: &mut ConceptMemory, span: &[String], subject: bool) -> Option<String> {
    let words: Vec<String> = span.iter().map(|w| w.to_lowercase()).collect();
    let mut best: Option<(usize, usize, u64)> = None; // (length, start, id)
    for len in (1..=MAX_WORDS.min(words.len())).rev() {
        for start in 0..=words.len() - len {
            let part = &words[start..start + len];
            if len == 1 && (SKIP.contains(&part[0].as_str()) || part[0].chars().all(|c| c.is_ascii_digit())) {
                continue;
            }
            if part.first().is_some_and(|w| SKIP.contains(&w.as_str())) {
                continue;
            }
            let Some(id) = exact_with_lemma(memory, part) else { continue };
            let better = match best {
                None => true,
                Some((l, s, _)) => len > l || (len == l && if subject { start > s } else { start < s }),
            };
            if better {
                best = Some((len, start, id));
            }
        }
        if best.is_some() {
            break;
        }
    }
    let id = match best {
        Some((_, _, id)) => id,
        None => {
            // The matcher's further rules (fuzzy within its limits); name tokens are never used.
            let m = match_paragraph(memory, &span.join(" "));
            let hit = if subject { m.matches.last() } else { m.matches.first() };
            hit.filter(|h| !SKIP.contains(&h.surface.to_lowercase().as_str()))?.concept
        }
    };
    memory.name_of(id).map(str::to_string)
}
