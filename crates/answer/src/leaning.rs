//! The words and names a follow-up is read by: what belongs to something, what there is only one
//! of, the names in a line, and a line with its pointers filled in.

use understand::text::words;

use crate::asks::filled;

pub(crate) const HE: &[&str] = &["he", "him", "his", "she", "her", "hers"];

/// Belongs to something: without "of …" it can only be that of what was talked about.
pub(crate) const OWNED: &[&str] = &[
    "purpose", "meaning", "reason", "result", "results", "outcome", "cause", "causes", "effect", "effects", "theme", "title", "plot", "role", "size", "height", "length", "width", "depth", "weight", "age", "color", "colour", "origin", "origins", "history", "population", "capital", "author", "creator", "founder", "name", "symptoms", "treatment", "difference", "differences", "advantages", "disadvantages", "benefits", "risks",
    "main character", "main characters", "main theme", "main purpose", "main reason", "main cause", "main causes", "scientific name", "genre", "budget", "premise", "structure", "function", "functions", "importance", "significance", "impact", "opposite", "ending", "beginning", "setting", "characters", "goal", "goals", "story", "language", "currency", "climate", "temperature", "speed", "surface area", "total", "average", "cost", "price", "process", "types", "symbol", "original purpose", "economy", "country of origin", "reaction", "response",
];

/// "What are some examples?" is owned too, without "the".
pub(crate) const SOME: &[&str] = &["examples", "example", "methods", "types", "kinds", "reasons", "benefits", "symptoms", "causes", "effects", "advantages", "disadvantages", "ingredients"];
/// There is one of these, or everyone means the same: "the sun", "the heart".
pub(crate) const ONE: &[&str] = &[
    "sun", "moon", "earth", "sky", "sea", "ocean", "world", "universe", "internet", "web", "weather", "equator", "bible", "quran", "torah", "koran", "alphabet", "milky way", "solar system", "north pole", "south pole", "periodic table", "euro", "dollar", "pope", "police", "news", "future", "past", "environment", "atmosphere", "ozone layer",
    "greenhouse effect", "big bang", "stock market", "human body", "body", "brain", "heart", "liver", "skin", "stomach", "lungs", "kidneys", "eye", "eyes", "ear", "ears", "nose", "mouth", "tongue", "spine", "skull", "spleen", "pancreas", "immune system", "nervous system", "digestive system", "respiratory system", "circulatory system", "middle ages", "renaissance", "holocaust",
    "enlightenment", "speed of light", "flu", "piano", "guitar", "violin", "wheel", "telephone", "time", "date", "day",
];
/// What kind of thing something with a name is: "the agency" stands for one named before, unlike
/// "the keyboard" or "the manatee", which can mean all of them.
pub(crate) const KINDS: &[&str] = &[
    "agency", "organisation", "organization", "department", "company", "corporation", "firm", "brand", "business", "institution", "university", "college", "school", "church", "hospital", "bank", "club", "team", "band", "group", "party", "union", "committee", "commission", "council", "court", "ministry", "government", "army",
    "city", "town", "village", "country", "state", "region", "province", "county", "district", "island", "river", "lake", "mountain", "building", "bridge", "tower", "castle", "palace", "stadium", "airport", "station", "place", "site", "website",
    "book", "novel", "song", "album", "movie", "film", "show", "series", "season", "episode", "play", "poem", "painting", "article", "magazine", "newspaper", "record", "musical", "opera", "franchise", "trilogy", "sequel",
    "musician", "singer", "actor", "actress", "writer", "poet", "painter", "artist", "scientist", "anthropologist", "philosopher", "politician", "player", "athlete", "director", "producer", "president", "king", "queen", "emperor", "general", "man", "woman", "boy", "girl", "person", "couple", "killer", "winner", "character",
    "war", "battle", "revolution", "treaty", "policy", "law", "act", "amendment", "scandal", "event", "festival", "tournament", "championship", "election", "trial", "attack", "accident", "disaster", "programme", "program", "project", "campaign", "movement", "study", "experiment",
];
/// An item with this many pages about it is what its name means, also in small letters.
pub(crate) const KNOWN: u32 = 30;
pub(crate) const ASKS: &[&str] = &["what", "how", "why", "when", "where", "who", "which", "whose", "is", "are", "does", "do", "did", "can"];

pub(crate) fn group(word: &str) -> &'static [&'static str] {
    [&["it", "its", "that", "this"][..], &["he", "him", "his"], &["she", "her", "hers"], &["they", "them", "their", "theirs"]].into_iter().find(|g| g.contains(&word)).unwrap_or(&[])
}

/// The question with every word of the pointer's kind replaced by the name.
pub(crate) fn full(question: &str, word: &str, name: &str) -> Option<String> {
    let mut line = filled(question, word, name)?;
    line = ["and ", "so ", "but "].iter().find_map(|s| line.strip_prefix(s)).unwrap_or(&line).to_string();
    for w in group(word).iter().filter(|w| !["that", "this"].contains(*w)) {
        while !words(name).iter().any(|n| n == w) && words(&line).iter().any(|x| x == w) {
            // Filling in works on small letters, so the name before it gets its own back.
            line = filled(&line, w, name)?.replace(&name.to_lowercase(), name);
        }
    }
    Some(line)
}

/// The names in a line, by their capitals: "Ada Blick", "the House of Wug".
pub(crate) fn capitals(line: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut now: Vec<&str> = Vec::new();
    let mut close = |now: &mut Vec<&str>| {
        while now.last().is_some_and(|w| w.chars().all(char::is_lowercase)) {
            now.pop();
        }
        if !now.is_empty() {
            out.push(now.join(" "));
        }
        now.clear();
    };
    let all: Vec<&str> = line.split_whitespace().collect();
    // "Bridge to Terabithia", "Need for Speed": a small word between capitals is part of a title.
    let next_capital = |i: usize| all.get(i + 1).is_some_and(|n| n.trim_matches(|c: char| !c.is_alphanumeric()).chars().next().is_some_and(char::is_uppercase));
    for (i, raw) in all.iter().enumerate() {
        let w = raw.trim_matches(|c: char| !c.is_alphanumeric());
        let w = w.strip_suffix("'s").or_else(|| w.strip_suffix("’s")).unwrap_or(w);
        let capital = w.chars().next().is_some_and(char::is_uppercase) && w != "I" && !w.starts_with("I'");
        let asks = i == 0 && (understand::spans::said_around(&w.to_lowercase()) || now.is_empty() && !line.contains(&format!(" {w}")));
        let title = ["to", "for", "in", "on", "at", "a", "an", "with", "from", "into", "over", "under"].contains(&w) && next_capital(i) && !raw.ends_with(',');
        let joins = !now.is_empty() && (["of", "the", "de", "van", "von", "and", "la"].contains(&w) || title);
        if capital && !asks || joins {
            now.push(w);
        } else {
            close(&mut now);
        }
        if raw.ends_with([',', '.', '?', '!', ':']) || raw.ends_with("'s") {
            close(&mut now);
        }
    }
    close(&mut now);
    out
}

pub(crate) fn asks(line: &str) -> bool {
    words(line).first().is_some_and(|w| ASKS.contains(&w.as_str()) || ["was", "were", "has", "have", "had", "could", "will", "would", "tell", "in", "at", "on"].contains(&w.as_str()))
}

/// "France or Paris".
pub(crate) fn either(names: &[String]) -> String {
    let (last, first) = names.split_last().expect("two or more");
    format!("{} or {last}", first.join(", "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_names_in_a_line() {
        let of = |l: &str| capitals(l);
        assert_eq!(of("When did Ada Blick go to the House of Wug?"), ["Ada Blick", "House of Wug"]);
        assert_eq!(of("Is Zorbia's river long?"), ["Zorbia"]);
        assert!(of("What is a lamp?").is_empty() && of("how tall is it").is_empty());
        assert_eq!(of("what is Bridge to Terabithia?"), ["Bridge to Terabithia"]);
        assert_eq!(of("Who made Need for Speed?"), ["Need for Speed"]);
        assert_eq!(of("Do you mean France or Paris?"), ["France", "Paris"]);
    }

    #[test]
    fn puts_the_name_in_every_place() {
        assert_eq!(full("When was she born and what did her mother do?", "she", "Ada Blick").as_deref(), Some("when was Ada Blick born and what did Ada Blick's mother do"));
        assert_eq!(full("what is its population", "its", "Zorbia").as_deref(), Some("what is Zorbia's population"));
    }
}
