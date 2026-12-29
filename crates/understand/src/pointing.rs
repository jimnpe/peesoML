//! Questions that point at something the line doesn't name: "what is its genre?", "what's the
//! address?", "when does the event start?", "anything else?". When the chat named nothing
//! either, the only honest reply is to ask which one is meant.

use crate::shape::{fit, strip_end, strip_start};
use crate::text::words;

/// What is missing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Missing {
    /// A pointing word: "it", "their".
    Pointer(String),
    /// What the address, the price … belongs to.
    Whole(String),
    /// Which event, which restaurant.
    Which(String),
    /// "Anything else?" with nothing before it.
    Other,
}

const POINTERS: &[&str] = &["it", "its", "they", "them", "their", "theirs", "he", "him", "his", "she", "her", "hers", "there", "that"];
/// What something has: an address, a price. Without "of …" nothing says whose.
const PARTS: &[&str] = &[
    "address", "addresses", "street address", "phone number", "phone", "telephone number", "number", "contact number", "contact information", "postcode", "post code", "postal code", "zip code", "area", "price", "prices", "price range", "total price", "cost", "total cost", "full cost", "fee", "entrance fee", "entry fee", "admission fee", "total", "fare", "rating", "ratings", "star rating", "average rating", "genre", "director", "cast", "plot", "menu",
    "reference number", "confirmation number", "location", "exact location", "arrival time", "departure time", "start time", "starting time", "end time", "duration", "opening hours", "hours", "date", "day", "name", "title", "website", "email", "email address", "check in time", "reviews", "rent", "balance", "travel time", "cuisine", "type", "population", "capital", "capital city", "founder", "author", "birthday",
];
/// A thing one can only mean when it was named before.
const THINGS: &[&str] = &[
    "event", "venue", "restaurant", "hotel", "place", "flight", "return flight", "outbound flight", "onward flight", "bus", "train", "movie", "film", "song", "show", "ticket", "tickets", "car", "apartment", "property", "house", "dentist", "doctor", "salon", "theatre", "theater", "shop", "store", "appointment", "meeting", "game", "concert", "museum", "park", "attraction", "guesthouse", "taxi", "cab", "ride", "plane", "book", "album", "party", "class", "therapist", "stylist", "bus station", "airport", "station", "trip", "area", "room", "cinema", "plan", "one",
];
const OPENERS: &[&str] = &[
    "hey", "hi", "hello", "yes", "yeah", "yep", "no", "ok", "okay", "please", "so", "and", "but", "also", "then", "now", "great", "good", "perfect", "sure", "well", "oh", "actually", "cool", "alright", "awesome", "nice", "excellent", "wonderful", "hmm", "right", "wow", "thanks", "amazing",
];
/// "I need the address", "can you give me their number": the thing itself is asked for.
const ASKING: &[&str] = &[
    "can you tell me", "could you tell me", "please tell me", "tell me", "let me know", "please let me know", "do you know", "do you have", "can you give me", "could you give me", "can you please give me", "give me", "just give me", "i need", "i just need", "i need to know", "i want to know", "i would like to know", "i would like", "i would like to have", "can i have", "could i have", "may i have", "can i get", "could i get", "can you get me", "please get me", "get me", "i want", "can you grab me", "can you pass me", "can you just give me", "could i get", "i would also like", "can you provide", "please provide", "provide me with", "send me", "can you send me", "please send me", "please give me", "what about", "how about", "and what about", "could i please have", "can i please have", "can i also get", "can i also have", "do you happen to know", "can you please tell me", "i will need", "get", "can you confirm", "could you confirm", "please confirm", "i wish to know", "find out",
];
const CLOSERS: &[&str] = &["please", "again", "then", "too", "now", "for me", "to me", "thanks", "thank you", "exactly", "there", "of it", "for it", "of that", "for that", "as well", "in total", "in all"];
const ASKS: &[&str] = &["what", "where", "when", "who", "which", "how", "why", "is", "are", "was", "were", "does", "do", "did", "can", "could", "will", "would", "should", "has", "have", "had", "whose", "whats"];
/// Before a pointer these name nothing it could stand for.
const LIGHT: &[&str] = &[
    "bus", "airports", "stations", "category", "number", "numbers",
    "what", "where", "when", "who", "which", "how", "why", "is", "are", "was", "were", "does", "do", "did", "can", "could", "will", "would", "should", "has", "have", "had", "be", "been", "the", "a", "an", "of", "in", "on", "at", "to", "for", "from", "by", "with", "about", "and", "or", "i", "you", "me", "we", "my", "much", "many", "long", "far", "old", "big", "tall", "often", "late", "early", "soon", "time", "year", "day", "date", "kind", "type", "sort", "station", "area", "type", "color", "colour", "size", "month", "city", "country", "part", "parts", "airport",
    "tell", "give", "know", "please", "find", "get", "need", "want", "like", "just", "also", "any", "some", "more", "else", "other", "not", "good", "cost", "price", "rating", "address", "number", "phone", "information", "details", "say", "think", "mean", "use", "using", "used", "made", "make", "that", "this", "one", "there", "name", "called",
];

fn text(w: &[String]) -> String {
    w.join(" ")
}

/// "It" that stands for nothing: "is it raining", "how long does it take to boil an egg".
fn empty_it(w: &[String], at: usize) -> bool {
    const SKY: &[&str] = &[
        "raining", "snowing", "rain", "snow", "cold", "hot", "warm", "sunny", "cloudy", "windy", "humid", "foggy", "dark", "light", "late", "early", "time", "monday", "tuesday", "wednesday", "thursday", "friday", "saturday", "sunday", "christmas", "true", "possible", "okay", "ok", "outside", "tonight", "going", "today", "day",
    ];
    let rest = &w[at + 1..];
    // "What time is it right now", "is it a gas or a liquid", "is it spelled casual".
    let clock = at > 0 && w[at - 1] == "is" && w[..at].iter().any(|x| ["time", "day", "date", "year", "month"].contains(&x.as_str()));
    let says = rest.first().is_some_and(|x| ["spelled", "spelt", "pronounced", "written", "the", "said", "better", "best", "worth", "legal", "normal", "safe", "ok"].contains(&x.as_str()));
    let known = w[..at].iter().any(|x| ["know", "think", "say"].contains(&x.as_str()));
    if w[at] == "it" && (clock || says && rest.len() > 1 || known && !rest.is_empty()) {
        return true;
    }
    w[at] == "it" && (rest.iter().any(|x| ["to", "that", "if", "when", "for", "like", "since", "until", "mean", "seem", "about", "called"].contains(&x.as_str()) || SKY.contains(&x.as_str())) || rest.is_empty() && at > 0 && w[at - 1] == "is" && ["time", "day", "date", "year", "month", "late"].iter().any(|t| w[..at].iter().any(|x| x == t)))
}

/// The pointer in a question that nothing in the line explains. `before`: what the line said
/// earlier.
fn pointer(w: &[String], before: &[String]) -> Option<String> {
    let light = |x: &String| LIGHT.contains(&x.as_str()) || OPENERS.contains(&x.as_str());
    let at = w.iter().position(|x| POINTERS.contains(&x.as_str()))?;
    // "Are there people on Mars?", "is that true?", "how are you there".
    let word = w[at].as_str();
    if word == "there" && (at == 0 || ["is", "are", "was", "were", "will", "be", "out", "up"].contains(&w[at - 1].as_str()) || at + 1 < w.len()) {
        return None;
    }
    // "How much would that be?"
    let sum = word == "that" && at > 1 && ["would", "will", "does", "did"].contains(&w[at - 1].as_str()) && w.len() <= 8 && w[0] == "how";
    if word == "that" && !sum && !(at + 1 == w.len() && w.len() > 2 || w.get(at + 1).is_some_and(|x| THINGS.contains(&x.as_str())) && at + 2 == w.len()) {
        return None;
    }
    // "What time is it in Leeds", "do they drink tea in Leeds": said of a place, of people there.
    if w[at..].iter().rposition(|x| x == "in" || x == "at").is_some_and(|i| i > 0 && w.get(at + i + 1).is_some_and(|x| !["and", "all", "total", "or"].contains(&x.as_str()))) {
        return None;
    }
    if ["his", "her", "hers", "he", "she", "him"].contains(&word) && w.len() > 7 {
        return None;
    }
    (w[..at].iter().all(light) && before.iter().all(light) && !empty_it(w, at)).then(|| word.to_string())
}

/// The first of the parts a list names ("phone number and the address"), and what follows them.
fn parts(w: &[String]) -> (Option<String>, &[String]) {
    let (mut first, mut rest) = (None, w);
    loop {
        let skip = rest.iter().take_while(|x| ["and", "the", "also", "too", "plus", "a"].contains(&x.as_str())).count();
        let next = &rest[skip..];
        // "The room price", "the ticket price".
        let next = if next.len() > 1 && next[0] != "one" && THINGS.contains(&next[0].as_str()) && PARTS.contains(&next[1].as_str()) { &next[1..] } else { next };
        let Some(n) = (1..=3.min(next.len())).rev().find(|n| PARTS.contains(&text(&next[..*n]).as_str())) else { return (first, rest) };
        first = first.or_else(|| Some(text(&next[..n])));
        rest = &next[n..];
    }
}

/// What a question sentence lacks. `before`: the words the line said before it.
fn one(sentence: &str, before: &[String]) -> Option<Missing> {
    let mut w = words(sentence);
    strip_start(&mut w, OPENERS);
    strip_end(&mut w, CLOSERS);
    w.retain(|x| !["just", "also", "please", "actually", "really"].contains(&x.as_str()));
    let asked = strip_start(&mut w, ASKING);
    if w.is_empty() || w.len() > 14 {
        return None;
    }
    if other(&w) {
        return Some(Missing::Other);
    }
    if w.len() <= 4 && ["its", "their", "his", "her"].contains(&w[0].as_str()) && parts(&w[1..]).0.is_some() {
        return Some(Missing::Pointer(w[0].clone()));
    }
    let question = asked || ASKS.contains(&w[0].as_str());
    if !question && w.len() > 3 {
        return None;
    }
    // "What is the address", "I need the phone number and postcode", "address?".
    let mut part = w.clone();
    strip_start(&mut part, &["what is", "what are", "what was", "what would be", "what will be", "tell me", "give me", "where is", "when is", "how much is", "who is"]);
    let the = part.first().is_some_and(|x| x == "the");
    if the {
        part.remove(0);
    }
    let named = before.iter().any(|x| !LIGHT.contains(&x.as_str()) && !OPENERS.contains(&x.as_str()));
    let (first, rest) = parts(&part);
    if let Some(first) = first.filter(|_| the || asked || part.len() < w.len() || w.len() <= 2) && !named {
        // "The address": of what? "The address of that dentist": of which one?
        let rest = text(rest);
        let of = ["of the ", "of that ", "of this ", "for the ", "for that ", "for this ", "to the "].iter().find_map(|o| rest.strip_prefix(o));
        match of {
            None if rest.is_empty() && (the || asked || part.len() == w.len()) => return Some(Missing::Whole(first)),
            Some(t) if THINGS.contains(&t) => return Some(Missing::Which(t.to_string())),
            _ => {}
        }
    }
    // "The property's phone number".
    if the && !named && let Some(t) = part.first().and_then(|p| p.strip_suffix("'s")).filter(|t| THINGS.contains(t)) && parts(&part[1..]).0.is_some() {
        return Some(Missing::Which(t.to_string()));
    }
    // "The price of that train", "when does this event start".
    let that = w.windows(2).enumerate().filter(|(i, p)| p[1] != "one" || !w.get(i + 2).is_some_and(|x| ["can", "could", "should", "would", "might", "may", "must", "is", "has"].contains(&x.as_str()))).map(|(_, p)| p).find(|p| ["that", "this", "those", "these"].contains(&p[0].as_str()) && THINGS.contains(&p[1].as_str()));
    if let Some(p) = that.filter(|_| question && !named) {
        return Some(Missing::Which(p[1].clone()));
    }
    let kind = ["is", "was"].iter().find_map(|v| fit(&format!("what kind|type|sort|genre of {{x}} {v} it|that|this|he|she"), &w));
    if let Some(p) = kind.filter(|_| !named).map(|_| w[w.len() - 1].clone()).or_else(|| if question { pointer(&w, before) } else { None }) {
        return Some(Missing::Pointer(p));
    }
    let thing = |t: &str| [
        format!("what|which time|day|date is|does|do|did|will|was the {t} [start|starts|begin|end|leave|arrive|depart|land|reach|come|open|close|at|on|playing|showing|be] [me|here|there]"), format!("when is|does|do|did|will|was the {t} [start|begin|end|leave|arrive|depart|land|reach|come|open|close|at|be] [me|here|there]"),
        format!("where is|was the {t} [at|located|held|playing|showing]"), format!("how much is|does|do|are|will|did the {t} [cost|be]"), format!("how long is|does|will the {t} [last|take|be]"), format!("where does|will the {t} leave|depart|arrive|start [from|at]"),
        format!("what|which station|airport|address|area does|is the {t} [leave|depart|arrive|leaving|departing|arriving|located|in] [from|at|to|in]"), format!("what is|are the [phone] name|address|number|price|cost|rating|genre|location|postcode of|for the {t}"), format!("who is in|directed|sings|made|wrote the {t}"),
    ].iter().any(|s| fit(s, &w).is_some());
    THINGS.iter().find(|t| !t.contains(' ') && w.iter().any(|x| x == *t) && thing(t)).filter(|_| !named).map(|t| Missing::Which((*t).to_string()))
}

/// "What else?", "any other options?", "are there other buses available?".
fn other(w: &[String]) -> bool {
    const SHAPES: &[&str] = &[
        "[what|anything|something|who|where|any|and] [one|thing|is|are|do|does|have|can] [there|you] [have|got|anything|something|find|suggest] else [is|do|can|have] [there|you] [have|got|find|suggest|recommend]",
        "[is|are|got|do] [there|you] [have] anything|something else [available|there]", "are there any|some [other] alternatives [available]", "what are the [other] alternatives|options|choices", "do you have another|others|[any] other",
        "which one|ones [do|would|should|can|could] [you|i] [recommend|suggest|choose|pick|take|prefer]", "[are|is] [there|they] any others",
    ];
    // "Any other flights available", but not "are there any other planets".
    let kind = |x: &str| THINGS.contains(&x) || ["option", "choice", "date", "time", "alternative", "suggestion", "event", "bus", "location", "model", "place", "one"].contains(&x);
    let single = |x: &str| kind(x) || kind(x.trim_end_matches('s')) || kind(x.trim_end_matches("es"));
    let more = w.iter().position(|x| x == "other" || x == "another").is_some_and(|i| {
        let before = ["is", "are", "was", "were", "do", "there", "they", "you", "have", "any", "some", "what", "the"];
        let after = ["available", "there", "do", "are", "you", "have", "on", "other", "dates", "and", "is", "different"];
        i + 1 < w.len() && w[..i].iter().all(|x| before.contains(&x.as_str())) && w[i + 1..].iter().all(|x| single(x) || after.contains(&x.as_str()))
    });
    more || SHAPES.iter().any(|s| fit(s, w).is_some())
}

/// What the line's question lacks, when the chat before it named nothing.
/// Whether the line says "IT" in capitals among small letters: the field, not the pronoun.
pub fn says_the_field(line: &str) -> bool {
    line.split(|c: char| !c.is_alphanumeric()).any(|w| w == "IT") && line.chars().any(char::is_lowercase)
}

pub fn read(line: &str) -> Option<Missing> {
    if says_the_field(line) {
        return None;
    }
    // A title in quotes points at nothing: "when was "No, They Can't" released?".
    let quoted: Vec<&str> = line.split(['"', '“', '”']).collect();
    let unquoted = quoted.iter().enumerate().map(|(i, p)| if i % 2 == 1 && quoted.len() % 2 == 1 { "quoted" } else { p }).collect::<String>();
    let line = unquoted.as_str();
    let mut before: Vec<String> = Vec::new();
    for (s, _) in crate::request::sentences(line) {
        if let Some(m) = one(&s, &before) {
            return Some(m);
        }
        if crate::talk::read(&s).is_none() {
            before.extend(words(&s));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_nothing_names() {
        let p = |w: &str| Some(Missing::Pointer(w.into()));
        for (l, m) in [
            ("What is its genre?", p("its")), ("how much does it cost", p("it")), ("Yes. What is their phone number?", p("their")), ("what's the address?", Some(Missing::Whole("address".into()))), ("awesome, what's the phone number and postcode?", Some(Missing::Whole("phone number".into()))),
            ("what time does the event start?", Some(Missing::Which("event".into()))), ("anything else?", Some(Missing::Other)), ("Can I have their address please", p("their")), ("where is the venue?", Some(Missing::Which("venue".into()))), ("is it child friendly?", p("it")),
        ] {
            assert_eq!(read(l), m, "{l}");
        }
    }

    #[test]
    fn whole_questions_lack_nothing() {
        for l in [
            "what time is it?", "is it raining", "how long does it take to boil an egg", "is it possible to fly", "why do cats purr when they sleep", "what is the address of the town hall", "what is a rating", "are there people on Mars", "what is the capital of Spain", "My lamp broke. How do I fix it?",
            "what else can a lamp do", "what is the \"temperate zone\"?", "when was the \"No, They Can't\" book released?", "what is the price of gold", "is that true", "who is there", "what is the hotel industry", "how does a car work", "what is it like to be a bat", "when did Ada Blick write her first book", "what is an address",
        ] {
            assert_eq!(read(l), None, "{l}");
        }
    }
}
