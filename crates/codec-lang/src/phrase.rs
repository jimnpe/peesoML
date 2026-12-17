use hdc_math::HyperVector10k;

use crate::extract_trigrams;

/// Encodes a normalized multi-word phrase (e.g. `"bank card"`) for Cold storage by bundling each
/// whole word (weighted twice) with one bundle of the phrase's overlapping 3-character n-grams.
///
/// This mirrors the weighting `LangRulePack::encode_query` applies when lexicon and subword
/// vectors are mixed, so exact, partial, and typo'd queries resonate with the stored concept.
pub fn encode_phrase_with_ngrams(phrase: &str) -> HyperVector10k {
    let words: Vec<String> = phrase
        .split(|c: char| !c.is_alphanumeric() && c != '_')
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
        .collect();
    let grams: Vec<HyperVector10k> = words
        .iter()
        .flat_map(|w| extract_trigrams(w))
        .map(|g| HyperVector10k::from_label(&g))
        .collect();
    let mut parts = Vec::with_capacity(words.len() * 2 + 1);
    for word in &words {
        let hv = HyperVector10k::from_label(word);
        parts.push(hv);
        parts.push(hv);
    }
    if !grams.is_empty() {
        parts.push(HyperVector10k::bundle(&grams));
    }
    HyperVector10k::bundle(&parts)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::LangRulePack;

    #[test]
    fn phrase_vectors_resonate_with_exact_partial_and_unrelated_queries() {
        let mut pack = LangRulePack::default();
        for w in ["bank", "card", "rich"] {
            pack.bindings.insert(w.to_string(), w.to_string());
        }
        let node = encode_phrase_with_ngrams("bank card");
        assert!(pack.encode_query("bank card").similarity(&node) > 0.8);
        assert!(pack.encode_query("bank").similarity(&node) > 0.7);
        assert!(pack.encode_query("rich").similarity(&node) < 0.56);
        assert_eq!(encode_phrase_with_ngrams("Bank card"), node);
    }
}
