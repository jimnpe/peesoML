//! Turns free text (a fact or a question) into a `HyperVector10k`.
//!
//! Only content words count: stopwords and question words are dropped, then the remaining
//! words are encoded with `codec_lang::encode_phrase_with_ngrams` (each word twice plus one
//! bundle of 3-character n-grams), so "named" still overlaps "name" and typos still resonate.
//! This is lexical matching, not meaning: "pet" does not match "dog" unless both are written.

use hdc_math::HyperVector10k;

const STOPWORDS: &[&str] = &[
    "a", "an", "the", "and", "or", "but", "if", "of", "to", "in", "on", "at", "by", "for",
    "with", "from", "as", "is", "are", "was", "were", "be", "been", "being", "am", "do", "does",
    "did", "has", "have", "had", "it", "its", "this", "that", "these", "those", "there", "here",
    "what", "whats", "which", "who", "whom", "whose", "when", "where", "why", "how", "i", "me",
    "my", "mine", "you", "your", "yours", "we", "our", "us", "they", "their", "them", "he",
    "him", "his", "she", "her", "hers", "user", "users", "s", "can", "could", "would", "should",
    "will", "shall", "may", "might", "must", "about", "know", "tell", "remember", "please",
    "any", "some", "so", "than", "then", "too", "very", "just", "also", "not", "no", "yes",
    "into", "out", "up", "down", "again", "all", "each", "other", "such", "only", "own", "same",
];

const SUFFIXES: &[&str] = &[
    "ations", "ation", "ings", "ing", "ies", "ied", "ers", "er", "ed", "es", "ic", "ly", "s", "y",
];

/// Crude suffix stripping so "allergic", "allergies" and "allergy" share a stem ("allerg").
/// Keeps at least 4 letters, so short words are left alone.
pub fn stem(word: &str) -> &str {
    for suf in SUFFIXES {
        if let Some(base) = word.strip_suffix(suf)
            && base.chars().count() >= 4
        {
            return base;
        }
    }
    word
}

/// Lowercased content words of `text`, in order, with stopwords removed.
pub fn content_words(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
        .filter(|w| !STOPWORDS.contains(&w.as_str()))
        .map(|w| stem(&w).to_string())
        .collect()
}

/// Encodes `text` for storage or lookup. Returns `None` when it has no content words.
pub fn encode(text: &str) -> Option<HyperVector10k> {
    let words = content_words(text);
    if words.is_empty() {
        return None;
    }
    Some(codec_lang::encode_phrase_with_ngrams(&words.join(" ")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drops_stopwords_and_keeps_content() {
        assert_eq!(content_words("What is my dog's name?"), vec!["dog", "name"]);
        assert_eq!(stem("allergic"), stem("allergies"));
        assert_eq!(stem("allergy"), "allerg");
        assert!(encode("what is it?").is_none());
    }

    #[test]
    fn related_text_resonates_more_than_unrelated() {
        let fact = encode("The user's dog is named Biscuit").unwrap();
        let q = encode("what's my dog called?").unwrap();
        let other = encode("Prefers tabs over spaces in Python").unwrap();
        assert!(q.similarity(&fact) > q.similarity(&other) + 0.03);
    }
}
