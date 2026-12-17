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
    // Archaic function words (common in older public-domain books).
    "whilst", "thou", "thine", "shalt", "hath", "doth", "unto", "inasmuch", "hast", "dost", "wilt",
    "art", "thereof", "whereof", "wherein", "whence", "thence", "hither", "thither", "wherefore",
];

pub fn is_stopword(word: &str) -> bool {
    STOPWORDS.contains(&word)
}

/// One content word: lowercased, with whether it was capitalized in the text and whether it
/// starts a sentence (paragraph start, or after `.`, `!`, `?` or `:`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Token {
    pub word: String,
    pub capitalized: bool,
    pub sentence_start: bool,
}

/// Words of the paragraph; `None` marks a stopword or punctuation break, which ends a run
/// so multi-word phrases never span them.
fn words(text: &str) -> Vec<Option<Token>> {
    let mut out = Vec::new();
    let mut sentence_start = true;
    let mut rest = text;
    while !rest.is_empty() {
        let start = rest.find(|c: char| c.is_alphanumeric()).unwrap_or(rest.len());
        let gap = &rest[..start];
        if gap.contains(['.', '!', '?', ':']) {
            sentence_start = true;
        }
        if !gap.trim().is_empty() && !out.is_empty() {
            // Punctuation other than apostrophes and hyphens ends a run.
            if gap.chars().any(|c| !c.is_whitespace() && !matches!(c, '\'' | '’' | '-')) {
                out.push(None);
            }
        }
        rest = &rest[start..];
        let end = rest.find(|c: char| !c.is_alphanumeric() && c != '\'' && c != '’').unwrap_or(rest.len());
        let raw = rest[..end].trim_matches(['\'', '’']);
        rest = &rest[end..];
        if raw.is_empty() {
            continue;
        }
        let capitalized = raw.chars().next().is_some_and(char::is_uppercase);
        let w = raw.to_lowercase();
        let w = w.strip_suffix("'s").or_else(|| w.strip_suffix("’s")).unwrap_or(&w).to_string();
        let starts = std::mem::replace(&mut sentence_start, false);
        if w.chars().count() < 3 || w.chars().all(|c| c.is_ascii_digit()) || is_stopword(&w) {
            out.push(None);
        } else {
            out.push(Some(Token { word: w, capitalized, sentence_start: starts }));
        }
    }
    out
}

/// Runs of consecutive content words (split at stopwords and punctuation).
pub fn content_runs(text: &str) -> Vec<Vec<Token>> {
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

/// Number of content words (what the paragraph filter counts).
pub fn content_word_count(text: &str) -> usize {
    content_runs(text).iter().map(Vec::len).sum()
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
        let runs: Vec<Vec<String>> = content_runs("The old stone bridge, under a grey sky; the keeper's bucket.")
            .into_iter()
            .map(|r| r.into_iter().map(|t| t.word).collect())
            .collect();
        assert_eq!(runs, vec![vec!["old", "stone", "bridge"], vec!["grey", "sky"], vec!["keeper", "bucket"]]);
        let t = content_runs("Stone walls. Charles rode to Rouen; thou shalt see");
        let flat: Vec<&Token> = t.iter().flatten().collect();
        assert_eq!(flat.iter().map(|t| t.word.as_str()).collect::<Vec<_>>(), vec!["stone", "walls", "charles", "rode", "rouen", "see"]);
        assert!(flat[0].sentence_start && flat[2].sentence_start && !flat[4].sentence_start);
        assert!(flat[4].capitalized && !flat[3].capitalized);
        assert_eq!(singular_variants("berries"), vec!["berry", "berri", "berrie"]);
        assert!(singular_variants("glass").is_empty());
    }
}
