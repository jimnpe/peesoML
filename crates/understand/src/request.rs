//! Requests to do something out in the world: "book me a table", "I'm looking for a hotel", "add
//! it to my calendar", "play that song". peesoML can't do these, and saying so beats "I don't
//! know". Only a sentence that asks for the deed itself counts: "how do I book a flight?" and
//! "can I buy a car at 16?" are questions.

use crate::shape::strip_start;
use crate::text::words;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Request {
    /// Something to do, buy, play, write or find.
    Deed,
    /// Something to keep: a calendar entry, a reminder, a list.
    Keep,
}

/// Said before a request without changing it.
const POLITE: &[&str] = &[
    "hey", "hi", "hello", "yes", "yeah", "yep", "no", "ok", "okay", "please", "so", "and", "but", "also", "then", "now", "great", "good", "perfect", "sure", "well", "oh", "actually", "thanks", "thank you", "cool", "alright", "just", "peeso", "right", "still", "really", "kindly", "excellent", "awesome", "instead", "nice", "wonderful", "maybe", "perhaps", "how cool", "in addition",
];
/// Asks someone else to do it, or says what one wants.
const ASKED: &[&str] = &[
    "can you", "could you", "would you", "will you", "can yo", "could u", "can u", "can i get you to", "can you help me to", "can you help me", "could you help me", "would you help me", "please help me", "help me to", "help me", "i want you to", "i need you to", "i would like you to",
    "i need your help to", "i need help to", "i would like to", "i want to", "i need to", "i have to", "i wish to", "i am going to need to", "i would love to", "i was hoping to", "i am trying to", "i am looking to", "i wanna", "let us", "let me", "do you mind", "want to", "i could use some help", "could use some help", "i will need to", "i am ready to", "i am interested in", "will you help me", "will you help me to", "i wan to",
];
/// "I need …", "I'm looking for …": what follows is the thing wanted.
const WANTED: &[&str] = &[
    "i need", "i want", "i would like", "i would love", "i will need", "i am going to need", "i am looking for", "i am searching for", "i am in need of", "we need", "we want", "we would like", "we are looking for", "looking for", "can i have", "can i get", "could i have", "could i get", "may i have", "can we get", "i would need", "i require",
];
/// "Can I …": as likely a question about what is allowed, so it needs more to be a request.
const MAY: &[&str] = &["can i", "could i", "may i", "can we", "could we", "may we"];
const SOFT: &[&str] = &["also", "please", "just", "still", "actually", "really", "now", "maybe", "possibly", "to", "even", "first"];

/// Deeds in the world.
const DO: &[&str] = &[
    "book", "reserve", "schedule", "order", "buy", "purchase", "rent", "hire", "play", "call", "phone", "text", "email", "message", "send", "pay", "cancel", "transfer", "reschedule", "confirm my", "arrange", "deliver", "drive", "stream", "download", "print", "dial", "bring", "change", "wake", "cast", "withdraw", "reserving", "ordering",
];
/// Getting hold of something.
const FIND: &[&str] = &["find", "get", "locate", "search for", "look for", "look up", "search", "finding", "booking", "visiting", "seeing", "attending", "show", "suggest", "recommend", "grab", "fetch", "see", "visit", "check out", "look at"];
/// Going there or using it, which only counts after "I want to".
/// "Could we try a museum?"
const TRY: &[&str] = &["could we try", "can we try", "could we go to", "can we go to", "could i try"];
const GO: &[&str] = &["go", "eat", "dine", "stay", "watch", "attend", "travel", "fly", "listen", "make", "have", "take", "catch", "try", "plan", "look"];
/// What one books, buys, rides, watches or visits.
const THINGS: &[&str] = &[
    "restaurant", "restaurants", "hotel", "hotels", "guesthouse", "guesthouses", "guest house", "taxi", "taxis", "cab", "train", "trains", "bus", "buses", "flight", "flights", "ticket", "tickets", "table", "room", "rooms", "seat", "seats", "reservation", "reservations", "booking", "appointment", "appointments",
    "movie", "movies", "film", "films", "song", "songs", "music", "playlist", "event", "events", "concert", "concerts", "doctor", "dentist", "therapist", "salon", "stylist", "hairdresser", "barber", "apartment", "apartments", "house", "houses", "home", "museum", "museums", "park", "parks", "attraction", "attractions", "theatre", "theater", "cinema", "nightclub", "pub",
    "bar", "cafe", "place to stay", "place to eat", "places to visit", "places to go", "place to go", "things to do", "something to do", "something to eat", "ride", "car", "rental car", "pizza", "food", "drink", "coffee", "groceries", "haircut", "shop", "store", "college", "colleges", "entertainment", "lodging", "accommodation", "accommodations", "diner", "takeaway", "delivery", "plane", "show", "shows", "game tickets", "psychologist", "psychiatrist", "place", "airport", "station", "somewhere", "seating", "something fun", "something nice", "round trip", "stuff to do",
];
/// Places one asks to have picked out, as "suggest a restaurant" does.
const BOOKED: &[&str] = &["restaurant", "restaurants", "hotel", "hotels", "guesthouse", "guesthouses", "taxi", "cab", "salon", "dentist", "doctor", "therapist", "accommodation", "accommodations", "cafe", "cafes", "bar", "pub", "apartment", "apartments", "car", "one", "another"];
/// Asked for in the words of a request, but as knowledge.
const ADVICE: &[&str] = &["idea", "ideas", "tip", "tips", "advice", "suggestion", "suggestions", "steps", "instructions", "explain", "guide", "ways", "difference", "differences", "options", "pros", "cons"];
const DEVICES: &[&str] = &["light", "lights", "lamp", "heating", "heater", "tv", "television", "radio", "music", "alarm", "speaker", "volume", "thermostat", "wifi", "subtitles", "captions"];
const WRITE: &[&str] = &["write", "draw", "compose", "draft", "sing", "paint", "tell", "design", "compose"];
const WORKS: &[&str] = &[
    "poem", "story", "song", "essay", "letter", "email", "script", "program", "code", "function", "haiku", "joke", "speech", "article", "post", "picture", "image", "logo", "novel", "rap", "lyrics", "tweet", "blog", "resume",
];
/// Turns "can you …" into a question about how things are.
/// Asked for as knowledge, even when it is about a hotel.
const FACTS: &[&str] = &["number", "address", "postcode", "price", "rating", "name", "menu", "list", "example", "examples", "names", "of the", "information", "info", "definition", "history", "summary", "facts", "about", "reviews", "time", "times", "cost", "fee", "date", "dates", "hours", "details", "contact"];
const WHEN: &[&str] = &["if", "when", "while", "without", "after", "before", "during", "at", "under", "how", "what", "why", "which", "who"];
const QUESTION: &[&str] = &["what", "where", "when", "who", "why", "how", "which", "whose", "is", "are", "does", "did", "should", "do"];
const LEAD: &[&str] = &["a", "an", "some", "any", "one", "two", "three", "four", "five", "six", "another", "me", "us", "my", "our", "it", "that", "this", "them"];

/// The sentences of a line, each without its end mark, and whether that was a question mark.
pub fn sentences(line: &str) -> Vec<(String, bool)> {
    let (mut out, mut now) = (Vec::new(), String::new());
    let c: Vec<char> = line.chars().collect();
    for (i, ch) in c.iter().enumerate() {
        let ends = matches!(ch, '.' | '!' | '?' | ';') && c.get(i + 1).is_none_or(|n| n.is_whitespace() || matches!(n, '.' | '!' | '?' | ';'));
        if ends {
            if now.chars().any(char::is_alphanumeric) {
                out.push((std::mem::take(&mut now).trim().to_string(), *ch == '?'));
            }
        } else {
            now.push(*ch);
        }
    }
    if now.chars().any(char::is_alphanumeric) {
        out.push((now.trim().to_string(), false));
    }
    out
}

fn has(w: &[String], phrases: &[&str]) -> bool {
    let line = format!(" {} ", w.join(" "));
    phrases.iter().any(|p| line.contains(&format!(" {p} ")))
}

fn starts<'a>(w: &'a [String], phrases: &[&str]) -> Option<&'a [String]> {
    phrases.iter().filter(|p| p.split(' ').count() <= w.len() && p.split(' ').zip(w).all(|(a, b)| a == b)).map(|p| &w[p.split(' ').count()..]).min_by_key(|r| r.len())
}

/// "The address of a hotel", not "a hotel at a good price": knowledge about a thing, not the thing.
fn facts(w: &[String]) -> bool {
    let first = |list: &[&str]| (0..w.len()).find(|&i| list.iter().any(|p| p.split(' ').enumerate().all(|(k, x)| w.get(i + k).is_some_and(|y| y == x))));
    first(FACTS).is_some_and(|f| first(THINGS).is_none_or(|t| f < t))
}

/// The request one sentence makes.
fn one(sentence: &str) -> Option<Request> {
    let mut w = words(sentence);
    strip_start(&mut w, POLITE);
    if w.is_empty() || QUESTION.contains(&w[0].as_str()) && !has(&w, &["do you mind"]) {
        return None;
    }
    w.retain(|x| !["also", "please", "actually", "kindly", "really"].contains(&x.as_str()));
    // "I do need to book it".
    if w.len() > 2 && w[0] == "i" && w[1] == "do" && w[2] != "not" {
        w.remove(1);
    }
    if let Some(thing) = starts(&w, WANTED).filter(|t| !t.first().is_some_and(|x| x == "you")) {
        let known = has(thing, &["to know", "to find out", "to understand", "to learn"]);
        let asks = starts(&w, &["can i", "could i", "may i", "can we"]).is_some();
        // "Can I have a dog in a rented house?" is a question.
        return (!known && !facts(thing) && has(thing, THINGS) && !(asks && has(thing, &WHEN[..9])) && thing.first().is_some_and(|t| t != "to")).then_some(Request::Deed).or_else(|| act(&w, thing.first().is_some_and(|t| t == "to")));
    }
    act(&w, false)
}

fn act(w: &[String], _wanted: bool) -> Option<Request> {
    let (rest, asked, may) = match (starts(w, ASKED), starts(w, MAY)) {
        (Some(r), _) => (r, true, false),
        (_, Some(r)) => (r, true, true),
        _ => (w, false, false),
    };
    let mut rest = rest.to_vec();
    strip_start(&mut rest, SOFT);
    let ahead = strip_start(&mut rest, &["go ahead and"]);
    let wants = asked && w[0] == "i";
    let verb = rest.first()?.as_str();
    let to = rest.get(1).map_or("", String::as_str);
    let mine = has(&rest, &["me", "us", "my", "our", "it", "that", "this", "them", "these", "one"]);
    if keeps(&rest) {
        return Some(Request::Keep);
    }
    let told = rest.iter().skip(1).take(3).any(|x| ["whether", "if", "what", "which", "who", "how", "why"].contains(&x.as_str()));
    if told {
        // "Tell me how", "write me why", "confirm whether": an answer is wanted, not a deed.
        return None;
    }
    if ["write", "draw", "compose", "draft", "paint"].contains(&verb) && (LEAD.contains(&to) || ["about", "something"].contains(&to)) {
        return Some(Request::Deed);
    }
    if WRITE.contains(&verb) && has(&rest, WORKS) && (LEAD.contains(&to) || WORKS.contains(&to)) && (verb != "tell" || has(&rest, &["joke", "story"])) {
        return Some(Request::Deed);
    }
    if ["turn", "switch"].contains(&verb) && has(&rest, &["on", "off", "up", "down"]) && has(&rest, DEVICES) || (["set", "start", "stop", "pause"].contains(&verb) && has(&rest, &["timer", "alarm", "music", "song", "movie", "playlist"])) {
        return Some(Request::Deed);
    }
    // "Make a reservation", but not "make a list of drinks to order".
    let object: Vec<String> = rest.iter().take_while(|x| !["of", "for", "that", "which", "i", "to", "with", "about", "at", "from", "how", "in"].contains(&x.as_str())).cloned().collect();
    let made = ["reservation", "reservations", "booking", "appointment", "payment", "call", "transfer", "order", "purchase", "playlist", "event"];
    if verb == "make" && has(&object, &made) || verb == "check" && has(&rest, &["my calendar", "my schedule", "my email", "my emails", "my messages"]) && !has(&rest, WHEN) {
        return Some(Request::Deed);
    }
    // "Please book the rental for me".
    let polite = to == "the" && has(&rest, &["for me", "for us"]);
    let unsure = asked && !wants && has(&rest, WHEN) && !mine;
    // "Can I bring my dog on a bus?" asks what is allowed.
    if may && (["bring", "drive", "change", "call", "phone", "text", "print", "stream", "wake", "cast", "deliver", "send", "email", "message"].contains(&verb) || has(&rest, &["without"])) {
        return None;
    }
    if starts(&rest, DO).is_some() {
        let object = polite || ahead && rest.len() == 1 || LEAD.contains(&to) || has(&rest, THINGS);
        return (object && !unsure && !(may && !mine && has(&rest, WHEN))).then_some(Request::Deed);
    }
    let found = starts(&rest, FIND)?;
    let me = found.first().is_some_and(|x| x == "me" || x == "us");
    let thing = if me { &found[1..] } else { found };
    if thing.first().is_some_and(|x| WHEN[9..].contains(&x.as_str()) || x == "out") || may && !mine {
        return None;
    }
    // "Suggest some shows" asks what is good, not for a deed. "Suggest a restaurant" asks for one.
    let head = thing.iter().take_while(|x| !["that", "which", "with", "for", "in", "near", "at", "on", "to", "of", "where", "like", "around", "by", "or", "and", "there", "nearby", "please", "from", "instead"].contains(&x.as_str())).last();
    if ["suggest", "recommend"].contains(&verb) && !head.is_some_and(|h| BOOKED.contains(&h.as_str())) {
        return None;
    }
    let first = |list: &[&str]| thing.first().is_some_and(|x| list.contains(&x.as_str()));
    // "Give me a list of movies by X", "find the area of a room": asked for knowledge.
    let facts = facts(thing);
    let loose = !["show", "see"].contains(&verb) || wants;
    (!facts && !unsure && has(thing, THINGS) && (me || loose) && !(first(&["the"]) && !me && !wants)).then_some(Request::Deed).or_else(|| (!facts && me && ["find", "get", "bring"].contains(&verb) && first(&["a", "an", "some", "something", "one", "another", "other"])).then_some(Request::Deed))
}

/// "I'd like to go to a restaurant tonight".
fn goes(sentence: &str) -> bool {
    let mut w = words(sentence);
    strip_start(&mut w, POLITE);
    w.retain(|x| !["also", "please", "actually", "really"].contains(&x.as_str()));
    if starts(&w, TRY).is_some_and(|r| has(r, THINGS)) {
        return true;
    }
    let Some(rest) = starts(&w, &ASKED[20..]).filter(|_| w[0] == "i") else { return false };
    starts(rest, GO).is_some_and(|r| has(r, THINGS))
}

/// Calendar entries, reminders and lists.
fn keeps(w: &[String]) -> bool {
    let place = has(w, &["calendar", "schedule", "diary", "agenda", "list", "cart", "basket"]);
    let puts = ["add", "put", "save", "write", "enter", "log", "note"].contains(&w[0].as_str()) && has(w, &["my", "the"]) && place && has(w, &["to", "on", "in", "into", "onto"]);
    let reminds = starts(w, &["remind me to", "remind me about", "remind me on", "remind me at", "remind me in", "remind me tomorrow", "remind us"]).is_some();
    puts || reminds || (["set", "create", "make", "add"].contains(&w[0].as_str()) && has(w, &["reminder", "calendar event", "appointment"]))
}

/// The request a line makes, unless the line also asks a real question.
pub fn read(line: &str) -> Option<Request> {
    let parts = sentences(line);
    let asks = |s: &str| {
        let mut w = words(s);
        strip_start(&mut w, POLITE);
        w.first().is_some_and(|x| QUESTION[..13].contains(&x.as_str()))
    };
    // "I want to book a flight, what shall I do if it's full?" is a question, wherever it stands.
    let inside = |s: &str| s.split(',').flat_map(|c| c.split(" and ")).flat_map(|c| c.split(" but ")).any(asks) || has(&words(s), ADVICE);
    if parts.len() > 5 || parts.iter().any(|(s, _)| inside(s) || words(s).len() > 30) {
        return None;
    }
    let whole = |s: &str| one(s).or_else(|| goes(s).then_some(Request::Deed));
    // "That's great please reserve that", "yes that works I'd like to book".
    let tail = |s: &str| {
        let w = words(s).join(" ");
        ["please ", "i would like ", "i want ", "i need ", "can you ", "could you "].iter().filter_map(|m| w.find(&format!(" {m}")).map(|i| (w[..i].to_string(), w[i + 1..].to_string()))).find(|(a, _)| crate::talk::read(a).is_some()).and_then(|(_, b)| whole(&b))
    };
    let found = |s: &str| whole(s).or_else(|| tail(s));
    parts.iter().find_map(|(s, _)| found(s)).or_else(|| {
        // "Great, book it": the request after a comma.
        parts.iter().find_map(|(s, _)| s.split_once(',').and_then(|(_, r)| found(r)))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requests_to_do_something() {
        for l in ["book me a table for two", "I'm looking for a hotel", "can you find me a taxi?", "play some music", "order a pizza", "I'd like to go to a museum", "Thanks. Please book it.", "write a poem about rain", "tell me a joke", "turn off the lights", "I need a dentist", "Can I get a cab?", "buy it"] {
            assert_eq!(read(l), Some(Request::Deed), "{l}");
        }
        for l in ["add this to my calendar please", "remind me to call Ada", "put milk on the shopping list", "set a reminder for noon"] {
            assert_eq!(read(l), Some(Request::Keep), "{l}");
        }
    }

    #[test]
    fn questions_are_no_requests() {
        for l in [
            "how do I book a flight?", "can I buy a car at 16?", "what is a hotel", "can you buy alcohol when you are 18?", "find the area of a room", "give me a list of movies by Ada Blick", "order the planets by size", "i want to know how trains work", "what is the best hotel in Leeds", "play is good for children",
            "can you drive without a license?", "find out who wrote Emma", "is a taxi a car", "I'm looking for the name of a movie. Who made it?", "do doctors book rooms", "I like hotels",
        ] {
            assert_eq!(read(l), None, "{l}");
        }
    }
}
