//! Whether a sentence someone says about themselves is a lasting fact ("my sister lives in
//! Leeds", "I'm allergic to nuts") or a passing remark ("I'm interested in it", "I had a long
//! day", "I'm looking for a hotel"). Only the first is worth an offer to remember it.

use crate::text::words;

const MINE: &[&str] = &["i", "we", "my", "our"];
/// What someone does, has or likes over time.
const HABITS: &[&str] = &[
    "live", "lived", "work", "worked", "like", "love", "hate", "dislike", "prefer", "own", "drive", "play", "study", "studied", "moved", "grew", "speak", "teach", "collect", "never", "always", "usually", "am", "have", "was", "enjoy", "use", "keep", "take",
];
/// A pointing word stands for something this chat is about, and says nothing later on.
const POINTING: &[&str] = &["it", "this", "that", "these", "those", "one", "ones", "them", "they", "there", "here", "something", "anything", "nothing", "everything", "else", "you", "your"];
const NOW: &[&str] = &[
    "today", "tonight", "now", "tomorrow", "yesterday", "currently", "later", "soon", "already", "again", "yet", "still", "just", "moment", "earlier", "recently", "next", "last", "ago", "instead", "also", "too", "only", "minute", "sorry", "sure", "afraid", "please",
];
/// How something is at the moment, or what is wrong with it.
const STATES: &[&str] = &[
    "broken", "dead", "late", "sick", "ill", "tired", "full", "empty", "stuck", "lost", "gone", "ready", "done", "wrong", "problem", "problems", "trouble", "issue", "issues", "question", "questions", "help", "headache", "cold", "idea", "ideas", "preference", "preferences", "opinion", "clue", "doubt", "doubts", "choice", "plan", "plans", "time", "appointment",
    "meeting", "reservation", "budget", "guess", "point", "how", "what", "why", "whether", "if", "bored", "busy", "hungry", "thirsty", "confused", "worried", "slow", "noisy", "down", "crashing", "failing", "leaking", "hurts", "bad", "long", "error",
];
/// "I am …" of someone's life; other words after it are moods and doings.
const BEING: &[&str] = &["from", "allergic", "born", "married", "single", "divorced", "retired", "vegetarian", "vegan", "diabetic", "deaf", "blind", "colorblind", "left", "called", "named", "intolerant", "pregnant", "years"];
const ERRANDS: &[&str] = &["to find", "to book", "to get", "to go", "to buy", "to see", "to know", "to order", "to reserve", "to have", "finding", "booking", "buying", "getting", "looking", "to make", "to pay", "to use", "price", "range", "option", "options"];

pub fn lasting(sentence: &str) -> bool {
    let w = words(sentence);
    let line = format!(" {} ", w.join(" "));
    let any = |list: &[&str]| list.iter().any(|x| line.contains(&format!(" {x} ")));
    if w.len() < 3 || !MINE.contains(&w[0].as_str()) || any(POINTING) || any(NOW) || any(STATES) || any(ERRANDS) || crate::request::read(sentence).is_some() {
        return false;
    }
    if matches!(w[0].as_str(), "my" | "our") {
        // "My day was horrible" is over.
        return w.len() > 3 && !any(&["was", "were", "day"]);
    }
    let typed: Vec<&str> = sentence.split_whitespace().collect();
    let after = w[2].as_str();
    match w[1].as_str() {
        "am" => {
            let thing = ["a", "an", "the"].contains(&after) && w.get(3).is_some_and(|x| !["bit", "little", "lot", "couple", "fan"].contains(&x.as_str()));
            // "I'm Dutch", "I'm Ada".
            let name = typed.last().is_some_and(|x| x.starts_with(char::is_uppercase)) && w.len() <= 4 && after != "in";
            thing || name || any(BEING) || after.chars().all(|c| c.is_ascii_digit())
        }
        "was" => any(&["born", "raised"]),
        "have" => !after.ends_with("ed") && !["been", "to", "got", "no", "had", "heard", "seen", "not", "done", "gone"].contains(&after),
        "take" | "use" | "keep" => w.len() >= 4 && !["the", "a", "an"].contains(&after),
        // "I like the red shirt" is about a choice; "I like sports" is about the person.
        "like" | "love" | "hate" | "prefer" | "dislike" | "enjoy" => after != "the",
        v => HABITS.contains(&v),
    }
}

#[cfg(test)]
mod tests {
    use super::lasting;

    #[test]
    fn facts_about_a_person_and_passing_remarks() {
        for l in ["my cat is called Rex", "my sister lives in Leeds", "I am allergic to nuts", "I'm a nurse", "I like adventure movies", "we have two dogs", "I live in Leeds", "I was born in 1980", "my bike is in the shed", "I work at a bakery", "I'm 45 years old", "I never eat meat", "I'm Dutch"] {
            assert!(lasting(l), "{l}");
        }
        for l in ["I like it", "I'm interested in it", "I'm also looking for a hotel", "I have no preference on the price range", "I'm in newark and would like to watch a show", "I'm so tired of this", "I had a long day", "my printer is broken", "my day was horrible", "I like the first option", "I have a question", "I am interested in finding a nightclub", "I'm bored", "I bought milk", "I have to go", "I love that song", "I was wondering"] {
            assert!(!lasting(l), "{l}");
        }
    }
}
