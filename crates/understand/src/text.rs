//! Text clean-up shared by every rule.

const DETERMINERS: [&str; 9] = ["a", "an", "the", "my", "your", "our", "some", "any", "this"];

/// Lowercase, contractions expanded, punctuation dropped (apostrophes inside words kept).
pub fn normalise(line: &str) -> String {
    let lower = line.trim().to_lowercase().replace('’', "'");
    let expanded = lower.replace("what's", "what is").replace("where's", "where is").replace("who's", "who is").replace("won't", "will not");
    let cleaned: String = expanded.chars().map(|c| if c.is_alphanumeric() || c == '\'' || c == ',' { c } else { ' ' }).collect();
    cleaned.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Drops leading determiners and trailing commas: "a microwave" → "microwave".
pub fn phrase(raw: &str) -> String {
    let mut words: Vec<&str> = raw.split(' ').map(|w| w.trim_matches(',')).filter(|w| !w.is_empty()).collect();
    while words.first().is_some_and(|w| DETERMINERS.contains(w)) {
        words.remove(0);
    }
    words.join(" ")
}

/// Contractions and common spellings the plain clean-up leaves alone, one word to several.
const EXPAND: [(&str, &str); 39] = [
    ("whats", "what is"), ("wheres", "where is"), ("hows", "how is"), ("how's", "how is"), ("why's", "why is"),
    ("i'm", "i am"), ("im", "i am"), ("i'd", "i would"), ("i've", "i have"), ("ive", "i have"), ("i'll", "i will"),
    ("you're", "you are"), ("it's", "it is"), ("that's", "that is"), ("thats", "that is"), ("there's", "there is"),
    ("they're", "they are"), ("isn't", "is not"), ("aren't", "are not"), ("can't", "can not"), ("cannot", "can not"), ("cant", "can not"),
    ("don't", "do not"), ("dont", "do not"), ("didn't", "did not"),
    ("doesn't", "does not"), ("doesnt", "does not"), ("wasn't", "was not"), ("weren't", "were not"), ("wouldn't", "would not"), ("couldn't", "could not"), ("shouldn't", "should not"),
    ("haven't", "have not"), ("hasn't", "has not"), ("it'll", "it will"), ("that'll", "that will"), ("that'd", "that would"), ("it'd", "it would"), ("let's", "let us"),
];

/// The words of a line for the wording rules: normalised, contractions expanded, no commas.
pub fn words(line: &str) -> Vec<String> {
    normalise(line)
        .replace(',', " ")
        .split_whitespace()
        .flat_map(|w| EXPAND.iter().find(|e| e.0 == w).map_or(w, |e| e.1).split(' '))
        .map(str::to_string)
        .collect()
}
