//! Rules that split a remembered sentence into subject, relation (verb), slot and value, and
//! read which slot a question asks for. No learning: fixed word lists.
//!
//! "my server backup runs on Sunday nights" → subject "server backup", relation "runs",
//! slot when, value "on Sunday nights". The slot is `when` if the value names a time, `where`
//! if it starts with a place preposition, `who` if it is a name, otherwise `what`.

use std::fmt;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slot {
    When,
    Where,
    Who,
    What,
}

impl Slot {
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "when" => Some(Self::When),
            "where" => Some(Self::Where),
            "who" => Some(Self::Who),
            "what" => Some(Self::What),
            _ => None,
        }
    }
}

impl fmt::Display for Slot {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::When => "when",
            Self::Where => "where",
            Self::Who => "who",
            Self::What => "what",
        })
    }
}

pub(crate) const VERBS: [&str; 44] = [
    "is", "are", "was", "were", "am", "be", "runs", "run", "lives", "live", "works", "work", "comes", "come", "coming",
    "goes", "go", "going", "starts", "start", "begins", "begin", "happens", "happen", "stays", "stay", "meets", "meet",
    "opens", "open", "closes", "close", "leaves", "leave", "arrives", "arrive", "sits", "sit", "keeps", "keep", "kept",
    "called", "named", "has",
];
const PLACE: [&str; 11] = ["in", "at", "under", "on", "near", "behind", "inside", "beside", "next", "above", "below"];
const TIME: [&str; 35] = [
    "monday", "tuesday", "wednesday", "thursday", "friday", "saturday", "sunday", "mondays", "tuesdays", "wednesdays",
    "thursdays", "fridays", "saturdays", "sundays", "january", "february", "march", "april", "may", "june", "july",
    "august", "september", "october", "november", "december", "morning", "evening", "afternoon", "night", "nights",
    "weekend", "tomorrow", "tonight", "daily",
];
const DETERMINERS: [&str; 6] = ["a", "an", "the", "my", "our", "your"];

fn is_time(word: &str) -> bool {
    let w = word.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase();
    TIME.contains(&w.as_str()) || w.ends_with("am") && w[..w.len() - 2].chars().all(|c| c.is_ascii_digit()) && w.len() > 2
        || w.ends_with("pm") && w[..w.len() - 2].chars().all(|c| c.is_ascii_digit()) && w.len() > 2
        || matches!(w.as_str(), "o'clock" | "noon" | "midnight" | "every" | "weekly" | "monthly" | "yearly")
}

/// Subject, relation, slot and value of a sentence.
#[derive(Clone, Debug, PartialEq)]
pub struct Parts {
    pub subject: String,
    pub relation: String,
    pub slot: Slot,
    pub value: String,
}

pub fn parse(sentence: &str) -> Parts {
    let words: Vec<&str> = sentence.split_whitespace().collect();
    let lower: Vec<String> = words.iter().map(|w| w.to_lowercase()).collect();
    // The verb run starts at the first verb after the first word.
    let start = (1..words.len()).find(|&i| VERBS.contains(&lower[i].as_str()));
    let (subject_end, value_start) = match start {
        Some(s) => {
            let mut e = s;
            while e < words.len() && VERBS.contains(&lower[e].as_str()) {
                e += 1;
            }
            (s, e)
        }
        None => (words.len(), words.len()),
    };
    let mut subject: Vec<&str> = words[..subject_end].to_vec();
    while subject.first().is_some_and(|w| DETERMINERS.contains(&w.to_lowercase().as_str())) {
        subject.remove(0);
    }
    let relation = words[subject_end..value_start].join(" ").to_lowercase();
    let value = words[value_start..].join(" ");
    let first = lower.get(value_start).map(String::as_str).unwrap_or("");
    let timed = || understand::when::find(&value, understand::calendar::Moment::now()).is_some();
    let slot = if words[value_start..].iter().any(|w| is_time(w)) || timed() {
        Slot::When
    } else if PLACE.contains(&first) {
        Slot::Where
    } else if words.get(value_start).is_some_and(|w| w.chars().next().is_some_and(char::is_uppercase)) {
        Slot::Who
    } else {
        Slot::What
    };
    Parts { subject: subject.join(" ").to_lowercase(), relation, slot, value }
}

/// The slot a question asks for ("when does…", "what time…" → when), if it names one.
pub fn question_slot(question: &str) -> Option<Slot> {
    let q = question.trim().to_lowercase();
    if q.starts_with("when") || q.starts_with("what time") || q.starts_with("what day") || q.starts_with("how often") {
        Some(Slot::When)
    } else if q.starts_with("where") {
        Some(Slot::Where)
    } else if q.starts_with("who") {
        Some(Slot::Who)
    } else if q.starts_with("what") || q.starts_with("which") {
        Some(Slot::What)
    } else {
        None
    }
}

/// "my backup runs" → "your backup runs": the sentence as said back to the user.
pub fn second_person(text: &str) -> String {
    let text = text.replace('’', "'");
    let words: Vec<String> = text.split(' ').map(str::to_lowercase).collect();
    text.split(' ')
        .enumerate()
        .map(|(i, w)| match words[i].as_str() {
            "was" if i > 0 && words[i - 1] == "i" => "were".to_string(),
            "my" | "our" => "your".to_string(),
            "i've" => "you've".to_string(),
            "i'll" => "you'll".to_string(),
            "i'd" => "you'd".to_string(),
            "myself" => "yourself".to_string(),
            "mine" => "yours".to_string(),
            "i" | "me" => "you".to_string(),
            "i'm" => "you're".to_string(),
            "am" => "are".to_string(),
            _ => w.to_string(),
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Today's date where the user is, as YYYY-MM-DD.
pub fn today() -> String {
    understand::calendar::Moment::now().date.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_sentences_into_parts() {
        let p = parse("my server backup runs on Sunday nights");
        assert_eq!((p.subject.as_str(), p.relation.as_str(), p.slot, p.value.as_str()), ("server backup", "runs", Slot::When, "on Sunday nights"));
        assert_eq!(parse("the spare key is under the green pot").slot, Slot::Where);
        assert_eq!(parse("my exam is in three weeks").slot, Slot::When);
        assert_eq!(parse("my sister lives in Leeds").slot, Slot::Where);
        assert_eq!(parse("the plumber is coming on Friday morning").relation, "is coming");
        assert_eq!(parse("my dentist is Dr Patel").slot, Slot::Who);
        assert_eq!(parse("my favourite colour is green").slot, Slot::What);
        assert_eq!(question_slot("When does my backup run?"), Some(Slot::When));
        assert_eq!(question_slot("tell me about my backup"), None);
    }
}
