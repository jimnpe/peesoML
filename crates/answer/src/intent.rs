//! Question types, recognised with fixed rules (no learning). Anything the rules don't
//! cover is `Unknown`, which the answerer turns into "I don't know".

/// What the user asked for. Strings are the normalised phrase the question is about.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Intent {
    Greeting,
    /// "ugh, ... frustrated": a gentle line and one question.
    Frustration,
    /// "what is X" → IsA.
    WhatIs(String),
    /// "what is X used for" → UsedFor.
    UsedFor(String),
    /// "where is/are/do/does X ..." → AtLocation.
    Where(String),
    /// "what does X cause" → Causes, forward.
    Effects(String),
    /// "what could cause X", "X, what could cause that" → Causes, backward.
    CausesOf(String),
    /// "why X" → Causes backward and HasPrerequisite.
    Why(String),
    /// "opposite of X" → Antonym.
    Opposite(String),
    /// "what do X and Y have in common?" → facts both share.
    CommonGround(String, String),
    /// "if X stops / is removed, what happens?" → what depends on X, directly and through
    /// something else.
    WhatIf(String),
    /// "is X Y" → HasProperty / IsA from X to Y (Antonym to Y means no).
    IsProperty(String, String),
    /// "where did you learn that": credit for the last answer.
    Credit,
    /// "remember that ...": the fact to keep, as said.
    Remember(String),
    /// "forget that ...": the remembered thing to delete, as said.
    Forget(String),
    /// "what does X mean in slang?", "is X offensive?": X's labelled senses, with the label.
    Slang(String),
    /// "wrong", "that's not right": flag the last answer's facts (the reason, maybe empty).
    Wrong(String),
    /// Any other question: answered from personal memory if it matches, else "I don't know".
    Unknown(String),
}

const FRUSTRATION: [&str; 9] = ["ugh", "argh", "frustrated", "frustrating", "annoyed", "annoying", "fed up", "so mad", "hate this"];
const GREETINGS: [&str; 10] = ["hi", "hello", "hey", "hiya", "howdy", "yo", "good morning", "good afternoon", "good evening", "greetings"];
const DETERMINERS: [&str; 9] = ["a", "an", "the", "my", "your", "our", "some", "any", "this"];
/// "if I <verb> X": taking X away.
const REMOVE_VERBS: [&str; 12] = ["unplug", "remove", "turn off", "switch off", "take away", "take out", "lose", "break", "delete", "disconnect", "shut down", "get rid of"];
/// "if X <verb>": X going away.
const GONE_VERBS: [&str; 14] = ["stops working", "stopped working", "stops", "breaks", "fails", "dies", "goes down", "goes out", "runs out", "is removed", "is gone", "is unplugged", "is turned off", "disappears"];
/// Verbs that end a "where do X live" question (the location is asked of X, not the verb).
const WHERE_VERBS: [&str; 10] = ["live", "lives", "go", "goes", "grow", "grows", "come from", "comes from", "stay", "stays"];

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

fn after<'a>(text: &'a str, prefixes: &[&str]) -> Option<&'a str> {
    prefixes.iter().find_map(|p| text.strip_prefix(p).filter(|r| r.is_empty() || r.starts_with(' ')).map(str::trim))
}

/// "what do X and Y have in common", "what does X have in common with Y", "how are X and Y alike".
fn common_ground(t: &str) -> Option<Intent> {
    let pair = |a: &str, b: &str| Some(Intent::CommonGround(phrase(a), phrase(b)));
    if let Some(rest) = after(t, &["what do", "what does"]) {
        if let Some(both) = rest.strip_suffix(" have in common").or_else(|| rest.strip_suffix(" have in common with each other")) {
            let (a, b) = both.split_once(" and ")?;
            return pair(a, b);
        }
        let (a, b) = rest.split_once(" have in common with ").or_else(|| rest.split_once(" has in common with "))?;
        return pair(a, b);
    }
    let rest = after(t, &["how are", "how is"])?;
    let both = rest.strip_suffix(" alike").or_else(|| rest.strip_suffix(" similar"))?;
    let (a, b) = both.split_once(" and ")?;
    pair(a, b)
}

/// "if I unplug the router, what stops working?", "what happens if the fridge breaks?".
fn what_if(t: &str) -> Option<Intent> {
    let clause = after(t, &["if", "what happens if", "what would happen if", "what happens when", "when"])?;
    let clause = clause.split(',').next()?.split(" what ").next()?.trim();
    if let Some(rest) = after(clause, &["i", "you", "we", "someone"])
        && let Some(x) = REMOVE_VERBS.iter().find_map(|v| after(rest, &[v]))
    {
        return Some(Intent::WhatIf(phrase(x)));
    }
    GONE_VERBS.iter().find_map(|v| clause.strip_suffix(&format!(" {v}"))).map(|x| Intent::WhatIf(phrase(x)))
}

/// "wrong", "that's not right: ...": the user flags the last answer (and why).
const WRONG: [&str; 9] = ["that's not right", "that is not right", "that's wrong", "that is wrong", "that's not true", "that is not true", "not right", "wrong answer", "wrong"];
/// "what does X mean in slang", "is X offensive": the question asks how X is used.
const SLANG_ASK: [(&str, &str); 8] = [
    ("what does ", " mean in slang"),
    ("what does ", " mean informally"),
    ("what is the slang meaning of ", ""),
    ("what is the informal meaning of ", ""),
    ("slang meaning of ", ""),
    ("what is ", " slang for"),
    ("is ", " slang"),
    ("is ", " a slang word"),
];
const USAGE_WORDS: [&str; 7] = ["offensive", "derogatory", "a slur", "rude", "vulgar", "an insult", "a swear word"];

fn wrong(line: &str) -> Option<Intent> {
    let raw = line.trim().to_lowercase().replace('’', "'");
    WRONG.iter().find_map(|p| {
        let rest = raw.strip_prefix(p)?;
        let reason = rest.trim_start_matches([':', ',', '-', '.', '!', ' ', '—']);
        let ok = rest.is_empty() || rest.starts_with([':', ',', '-', '.', '!', '—']) || rest.starts_with(" because") || reason.is_empty();
        ok.then(|| Intent::Wrong(reason.trim_end_matches(['.', '!']).to_string()))
    })
}

fn slang(t: &str) -> Option<Intent> {
    for (pre, post) in SLANG_ASK {
        if let Some(x) = t.strip_prefix(pre).and_then(|r| r.strip_suffix(post)).filter(|x| !x.is_empty()) {
            return Some(Intent::Slang(phrase(x)));
        }
    }
    let rest = t.strip_prefix("is ")?;
    let x = USAGE_WORDS.iter().find_map(|w| rest.strip_suffix(&format!(" {w}")))?;
    let x = x.strip_suffix(" a word").or_else(|| x.strip_suffix(" word")).unwrap_or(x);
    Some(Intent::Slang(phrase(x.trim_start_matches("the word "))))
}

pub fn classify(line: &str) -> Intent {
    if let Some(w) = wrong(line) {
        return w;
    }
    let t = normalise(line);
    if let Some(s) = slang(&t) {
        return s;
    }
    let words: Vec<&str> = t.split(' ').collect();
    if let Some(rest) = after(&t, &["please forget that", "please forget about", "please forget", "forget that", "forget about", "forget"]) {
        return Intent::Forget(rest.to_string());
    }
    if let Some(rest) = after(&t, &["remember that", "please remember that", "remember"]) {
        return Intent::Remember(line.trim().split_once(char::is_whitespace).map_or(rest.to_string(), |(_, r)| {
            r.trim().strip_prefix("that ").unwrap_or(r.trim()).trim_end_matches(['.', '!']).to_string()
        }));
    }
    if ["where did you learn", "where did you get", "how do you know", "what is your source", "source for that"].iter().any(|p| t.contains(p)) {
        return Intent::Credit;
    }
    let bare = t.trim_end_matches(" there").trim_end_matches(',');
    if GREETINGS.contains(&bare) {
        return Intent::Greeting;
    }
    if FRUSTRATION.iter().any(|f| words.contains(f) || (f.contains(' ') && t.contains(f))) {
        return Intent::Frustration;
    }
    if let Some(pos) = t.find("opposite of ").or_else(|| t.find("antonym of ")) {
        let rest = &t[pos..];
        return Intent::Opposite(phrase(rest.split_once(" of ").map_or("", |x| x.1)));
    }
    for marker in [", what could cause that", ", what can cause that", ", what causes that"] {
        if let Some(pos) = t.find(marker) {
            return Intent::CausesOf(phrase(&t[..pos]));
        }
    }
    if let Some(x) = t.strip_suffix(", why") {
        return Intent::Why(phrase(x));
    }
    if let Some(i) = common_ground(&t).or_else(|| what_if(&t)) {
        return i;
    }
    if let Some(rest) = after(&t, &["what could cause", "what can cause", "what causes", "what might cause"]) {
        return Intent::CausesOf(phrase(rest));
    }
    if let Some(rest) = after(&t, &["what does", "what do", "what can", "what will"])
        && let Some(x) = rest.strip_suffix(" cause").or_else(|| rest.strip_suffix(" lead to"))
    {
        return Intent::Effects(phrase(x));
    }
    if let Some(rest) = after(&t, &["why does", "why do", "why is", "why are", "why did", "why", "explain why", "can you explain why", "tell me why"]) {
        // The cause asked about ends at the first comma ("ice floats, in simple words").
        return Intent::Why(phrase(rest.split(',').next().unwrap_or(rest)));
    }
    if let Some(rest) = after(&t, &["what is", "what are"])
        && let Some(x) = rest.strip_suffix(" used for").or_else(|| rest.strip_suffix(" for"))
    {
        return Intent::UsedFor(phrase(x));
    }
    if let Some(rest) = after(&t, &["where do", "where does", "where is", "where are", "where can i find", "where would i find"]) {
        let x = WHERE_VERBS.iter().find_map(|v| rest.strip_suffix(&format!(" {v}"))).unwrap_or(rest);
        return Intent::Where(phrase(x));
    }
    if let Some(rest) = after(&t, &["what is", "what are", "define"]) {
        return Intent::WhatIs(phrase(rest));
    }
    if let Some(rest) = after(&t, &["is", "are"])
        && let Some((x, y)) = rest.rsplit_once(' ')
    {
        return Intent::IsProperty(phrase(x), y.to_string());
    }
    Intent::Unknown(t)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognises_each_type() {
        assert_eq!(classify("Hello!"), Intent::Greeting);
        assert_eq!(classify("What is a dog?"), Intent::WhatIs("dog".into()));
        assert_eq!(classify("what's a toaster used for?"), Intent::UsedFor("toaster".into()));
        assert_eq!(classify("where do birds live?"), Intent::Where("birds".into()));
        assert_eq!(classify("what does smoking cause?"), Intent::Effects("smoking".into()));
        assert_eq!(classify("my car is noisy, what could cause that?"), Intent::CausesOf("car is noisy".into()));
        assert_eq!(classify("my car is noisy, why?"), Intent::Why("car is noisy".into()));
        assert_eq!(classify("explain why ice melts, briefly"), Intent::Why("ice melts".into()));
        assert_eq!(classify("what do a cow and a horse have in common?"), Intent::CommonGround("cow".into(), "horse".into()));
        assert_eq!(classify("what does milk have in common with cheese?"), Intent::CommonGround("milk".into(), "cheese".into()));
        assert_eq!(classify("if I unplug the fridge, what stops working?"), Intent::WhatIf("fridge".into()));
        assert_eq!(classify("what happens if the engine stops?"), Intent::WhatIf("engine".into()));
        assert_eq!(classify("why is the sky blue"), Intent::Why("sky blue".into()));
        assert_eq!(classify("what's the opposite of big?"), Intent::Opposite("big".into()));
        assert_eq!(classify("is ice cold?"), Intent::IsProperty("ice".into(), "cold".into()));
        assert_eq!(classify("Where did you learn that?"), Intent::Credit);
        assert_eq!(classify("remember that my dentist is on Elm St."), Intent::Remember("my dentist is on Elm St".into()));
        assert_eq!(classify("argh my printer jammed again"), Intent::Frustration);
        assert_eq!(classify("Forget that my backup runs on Sundays."), Intent::Forget("my backup runs on sundays".into()));
        assert!(matches!(classify("who won the game?"), Intent::Unknown(_)));
        assert_eq!(classify("wrong"), Intent::Wrong(String::new()));
        assert_eq!(classify("That's not right: it is a tool."), Intent::Wrong("it is a tool".into()));
        assert!(!matches!(classify("wrong way to plug in a cable?"), Intent::Wrong(_)));
        assert_eq!(classify("What does foo mean in slang?"), Intent::Slang("foo".into()));
        assert_eq!(classify("is the word foo offensive?"), Intent::Slang("foo".into()));
        assert_eq!(classify("what's the slang meaning of a foo?"), Intent::Slang("foo".into()));
        assert_eq!(classify("is ice cold?"), Intent::IsProperty("ice".into(), "cold".into()));
    }
}
