//! What research is asked for. "Can you find out?", "look it up" or "research it" ask to look up
//! the question left unanswered, and name nothing of their own. "Who is Tate McRae?" or "tell me
//! about The Mountain Goats" name a thing outright: everything after the fixed words is its
//! name, whether peesoML knows it or not.

use crate::shape::{fit, strip_end, strip_start};
use crate::text::words;

/// Small words a name may have inside it, written in lower case in a title.
pub const SMALL: [&str; 12] = ["of", "the", "and", "in", "on", "at", "for", "a", "an", "to", "de", "von"];

/// Each word with a capital, small words inside a name aside: "the mountain goats" → "The
/// Mountain Goats", "bank of england" → "Bank of England".
pub fn title_case(name: &str) -> String {
    let up = |w: &str| {
        let mut c = w.chars();
        c.next().map(|f| f.to_uppercase().chain(c).collect::<String>()).unwrap_or_default()
    };
    name.split(' ').enumerate().map(|(i, w)| if i > 0 && SMALL.contains(&w) { w.to_string() } else { up(w) }).collect::<Vec<_>>().join(" ")
}

/// Said around such a request without changing it.
const BEFORE: [&str; 22] = ["ok", "okay", "so", "then", "well", "yes", "yeah", "sure", "please", "just", "and", "but", "hey", "peeso", "alright", "go", "ahead", "maybe", "perhaps", "actually", "now", "right"];
const AFTER: [&str; 12] = ["please", "for me", "now", "then", "online", "on the internet", "on the web", "on wikipedia", "again", "anyway", "instead", "quickly"];
const ASKING: [&str; 16] = ["can you", "could you", "would you", "will you", "can u", "could u", "would you mind", "do you mind", "i want you to", "i need you to", "i would like you to", "you can", "you could", "why do not you", "why not", "try to"];

/// The deeds themselves, with what they may be done to.
const DEEDS: [&str; 12] = [
    "find out [more] [about] [it|that|this|them|him|her]",
    "look|search it|that|this|them|him|her up",
    "look|search up [it|that|this|them|him|her]",
    "research|google|check|search [it|that|this|them|him|her]",
    "search for it|that|this|them|him|her",
    "search|check|look online|on the internet|on the web",
    "look into it|that|this",
    "find it|that",
    "do [a|some] research|search [on it|that]",
    "try [to] [find out|look it up]",
    "have a look",
    "go and|to look",
];

/// Whether the line asks, and asks only, to look up what was left unanswered.
pub fn asks_research(line: &str) -> bool {
    let mut w = words(line);
    let mut before: Vec<&str> = BEFORE.to_vec();
    before.extend(ASKING);
    while strip_start(&mut w, &before) {}
    while strip_end(&mut w, &AFTER) {}
    if w.first().is_some_and(|x| x == "please") {
        w.remove(0);
    }
    !w.is_empty() && DEEDS.iter().any(|d| fit(d, &w).is_some_and(|s| s.x.is_empty() && s.y.is_empty()))
}

/// What comes before a name asked about outright, and what after it.
const NAMING: [(&str, &str); 9] = [
    ("who|what is|was|are|were", ""),
    ("tell me [more] about", ""),
    ("what do you know about", ""),
    ("what can you tell me about", ""),
    ("do you know|remember who|what", "is|was|are|were"),
    ("do you know|remember [about]", ""),
    ("have you [ever] heard of|about", ""),
    ("who|what the heck|hell is|are", ""),
    ("[and] what about", ""),
];

/// The name a line asks about by one of the shapes above, in lower case and whole, however
/// long: "who is tate mcrae" → "tate mcrae". `None` when the rest is a question of its own.
pub fn named(line: &str) -> Option<String> {
    let mut w = words(line);
    while strip_start(&mut w, &["so", "ok", "okay", "and", "but", "hey", "well", "please"]) {}
    while strip_end(&mut w, &["please", "exactly", "again", "then", "anyway"]) {}
    let w: Vec<&str> = w.iter().map(String::as_str).collect();
    let asks = ["what", "where", "when", "why", "who", "how", "which", "is", "are", "was", "were", "do", "does", "did", "can", "i", "you"];
    NAMING.iter().find_map(|(before, after)| crate::records::between(&w, before, after)).filter(|x| !x.split(' ').any(|w| asks.contains(&w)) && !x.rsplit(' ').next().is_some_and(|l| ["for", "from", "of", "with", "to", "in", "on", "at", "about", "like", "by"].contains(&l)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requests_to_research() {
        for l in ["can you find out?", "Could you look it up, please?", "research it", "look that up for me", "ok, search for it", "google it", "please find out", "can you search online?", "Go ahead and look it up.", "check online"] {
            assert!(asks_research(l), "{l}");
        }
        for l in ["can you find out who wrote it?", "look up at the sky", "what is research?", "find out", "I found out", "it's up"] {
            assert_eq!(asks_research(l), l == "find out", "{l}");
        }
    }

    #[test]
    fn names_asked_about() {
        assert_eq!(named("who is tate mcrae?").as_deref(), Some("tate mcrae"));
        assert_eq!(named("Tell me about The Mountain Goats").as_deref(), Some("the mountain goats"));
        assert_eq!(named("have you heard of Zorbia?").as_deref(), Some("zorbia"));
        assert_eq!(named("do you know who Ada Blick is?").as_deref(), Some("ada blick"));
        assert_eq!(named("how old is she?"), None);
        assert_eq!(named("who is the lead singer of the mountain goats?").as_deref(), Some("the lead singer of the mountain goats"));
        assert_eq!(named("what is it used for?"), None);
        assert_eq!(title_case("the mountain goats"), "The Mountain Goats");
        assert_eq!(title_case("bank of england"), "Bank of England");
    }
}
