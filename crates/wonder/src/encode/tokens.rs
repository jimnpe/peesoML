//! Turns a paragraph into candidate concept phrases: runs of consecutive content words,
//! tried longest-first (3, 2, then 1 word) against concept memory.

/// Common English function words that never name a concept on their own.
const STOPWORDS: &[&str] = &[
    "a", "about", "above", "after", "again", "against", "all", "also", "am", "an", "and", "any",
    "are", "as", "at", "be", "because", "been", "before", "being", "below", "between", "both",
    "but", "by", "can", "could", "did", "do", "does", "doing", "down", "during", "each", "even",
    "ever", "every", "few", "for", "from", "further", "had", "has", "have", "having", "he", "her",
    "here", "hers", "herself", "him", "himself", "his", "how", "i", "if", "in", "into", "is", "it",
    "its", "itself", "just", "may", "me", "might", "more", "most", "much", "must", "my", "myself",
    "no", "nor", "not", "now", "of", "off", "on", "once", "one", "only", "or", "other", "ought",
    "our", "ours", "ourselves", "out", "over", "own", "same", "shall", "she", "should", "so",
    "some", "such", "than", "that", "the", "thee", "their", "theirs", "them", "themselves", "then",
    "there", "these", "they", "thine", "this", "those", "thou", "though", "through", "thus", "thy",
    "to", "too", "under", "until", "up", "upon", "us", "very", "was", "we", "were", "what", "when",
    "where", "which", "while", "who", "whom", "whose", "why", "will", "with", "would", "ye", "yet",
    "you", "your", "yours", "yourself", "yourselves", "said", "says", "say", "like", "well",
    "many", "made", "make", "never", "always", "still", "quite", "rather", "almost", "already",
];

pub fn is_stopword(word: &str) -> bool {
    STOPWORDS.contains(&word)
}

/// Lowercased words of the paragraph; `None` marks a stopword or punctuation break, which
/// ends a run so multi-word phrases never span them.
fn words(text: &str) -> Vec<Option<String>> {
    let mut out = Vec::new();
    for raw in text.split(|c: char| !c.is_alphanumeric() && c != '\'' && c != '’') {
        let w = raw.trim_matches(['\'', '’']).to_lowercase();
        let w = w.strip_suffix("'s").or_else(|| w.strip_suffix("’s")).unwrap_or(&w).to_string();
        if w.chars().count() < 3 || w.chars().all(|c| c.is_ascii_digit()) || is_stopword(&w) {
            out.push(None);
        } else {
            out.push(Some(w));
        }
    }
    out
}

/// Runs of consecutive content words (split at stopwords and punctuation).
pub fn content_runs(text: &str) -> Vec<Vec<String>> {
    let mut runs = Vec::new();
    let mut current = Vec::new();
    for w in words(text) {
        match w {
            Some(w) => current.push(w),
            None if !current.is_empty() => runs.push(std::mem::take(&mut current)),
            None => {}
        }
    }
    if !current.is_empty() {
        runs.push(current);
    }
    runs
}

/// Simple English singular forms to try when the surface form has no exact concept.
pub fn singular_variants(word: &str) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(stem) = word.strip_suffix("ies") {
        out.push(format!("{stem}y"));
    }
    if let Some(stem) = word.strip_suffix("es") {
        out.push(stem.to_string());
    }
    if let Some(stem) = word.strip_suffix('s')
        && !word.ends_with("ss")
    {
        out.push(stem.to_string());
    }
    out.retain(|w| w.chars().count() >= 3);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_runs_at_stopwords_and_punctuation() {
        let runs = content_runs("The old stone bridge, under a grey sky; the keeper's bucket.");
        assert_eq!(runs, vec![vec!["old", "stone", "bridge"], vec!["grey", "sky"], vec!["keeper", "bucket"]]);
        assert_eq!(singular_variants("berries"), vec!["berry", "berri", "berrie"]);
        assert!(singular_variants("glass").is_empty());
    }
}
