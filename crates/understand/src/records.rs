//! Questions with one short answer from a record: when someone was born, who wrote something,
//! where a place is, how many people live there. Such a question names its thing outright, and
//! names can be long ("the lion the witch and the wardrobe"), so everything between the fixed
//! words is the name; whether there is such a name is for the records to say.

use crate::text::normalise;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Asked {
    Born,
    Died,
    BornIn,
    Founded,
    Founder,
    Started,
    Author,
    Wrote,
    Capital,
    CapitalOf,
    People,
    In,
}

use Asked::*;

/// What comes before the name and what after it; `a|b` is either word, `[a]` may be left out. An
/// end starting with "'s" wants the name as an owner ("France's capital").
const SHAPES: [(Asked, &str, &str); 78] = [
    (Born, "when was|is|were", "born"),
    (Born, "when", "was|were born"),
    (BornIn, "where", "was|were born"),
    (Founded, "when", "was|were founded|established|created|formed|started|built|constructed|written|painted|composed"),
    (Capital, "what the capital|capitol [city] of", "is"),
    (Born, "what|which year was", "born [in]"),
    (Born, "in what|which year was", "born"),
    (Born, "what|which day|date was", "born [on]"),
    (Born, "on what|which day|date was", "born"),
    (Born, "what is the birthday|birthdate of", ""),
    (Born, "what is the date|year of birth of", ""),
    (Born, "when is", "'s birthday"),
    (Born, "what is", "'s birthday|birthdate"),
    (Died, "when did", "die|pass [away]"),
    (Died, "what|which year did", "die [in]"),
    (Died, "in what|which year did", "die"),
    (Died, "what|which day|date did", "die [on]"),
    (Died, "on what|which day|date did", "die"),
    (BornIn, "where was|is|were", "born"),
    (BornIn, "what|which city|town|country|place|state was", "born in"),
    (BornIn, "in what|which city|town|country|place|state was", "born"),
    (BornIn, "what is the birthplace of", ""),
    (BornIn, "what is the place of birth of", ""),
    (BornIn, "what is", "'s birthplace"),
    (Founded, "when was|were", "founded|established|created|formed|started|incorporated|built|constructed|written|painted|composed"),
    (Founded, "when did", "come into existence|being"),
    (Founded, "what|which year was|were", "founded|established|created|formed|started|incorporated|built|constructed|written|painted|composed [in]"),
    (Founded, "in what|which year was|were", "founded|established|created|formed|started|incorporated|built|constructed|written|painted|composed"),
    (Founder, "who founded|established|started|created|cofounded", ""),
    (Founder, "who is|are|was|were the founder|founders|creator|creators|cofounder|cofounders of", ""),
    (Founder, "[what] [is|are] [the] name|names of [the] founder|founders|creator|creators of", ""),
    (Founder, "who is|are|was|were", "'s founder|founders|creator|creators"),
    (Founder, "who was|were", "founded|started|established|created by"),
    (Founder, "", "was|were founded|started|established|created by who|whom"),
    (Started, "what [company|companies|organisation|organization] did", "found|start|create|establish"),
    (Started, "what|which company|companies|organisation|organization did", "found|start|create|establish"),
    (Author, "who wrote|authored|penned the book|novel|play|poem", ""),
    (Author, "who wrote|authored|penned the [original] story|book|novel|play|poem of", ""),
    (Author, "who wrote|authored|penned", ""),
    (Author, "who has|had written [the] book|novel|play|poem", ""),
    (Author, "who has|had written", ""),
    (Author, "who is|are|was|were the author|authors|writer|writers of [the] book|novel|play|poem", ""),
    (Author, "who is|are|was|were the author|authors|writer|writers of", ""),
    (Author, "who is|was the author|writer that|who wrote", ""),
    (Author, "who is|was", "written by"),
    (Author, "[what] [is] [the] name of the author|writer|playwright of", ""),
    (Author, "who is|was the playwright of", ""),
    (Author, "", "was written by who|whom"),
    (Wrote, "what [book|books|novel|novels|play|plays] did|has|have", "write|written|wrote"),
    (Wrote, "what|which book|books|novel|novels|play|plays did|has|have", "write|written"),
    (Wrote, "what is|are the [most] [famous] book|books|novel|novels|play|plays by|of", ""),
    (Wrote, "what|which book|books|novel|novels is|are|was|were written by", ""),
    (Capital, "what|which is|was the capital|capitol [city] of", ""),
    (Capital, "what|which city is the capital|capitol [city] of", ""),
    (Capital, "what is|was", "'s capital|capitol [city]"),
    (Capital, "name the capital|capitol [city] of", ""),
    (Capital, "the|a capital|capitol [city] of", ""),
    (Capital, "capital|capitol [city] of", ""),
    (CapitalOf, "what|which country|state|province|region is", "the capital|capitol [city] of"),
    (CapitalOf, "what is", "the capital|capitol [city] of"),
    (CapitalOf, "what|which country|state|province|region has", "as its capital|capitol"),
    (CapitalOf, "", "is the capital|capitol [city] of what|which [country|state|province|region]"),
    (People, "what is|was the [current|total] population|populations of|in", ""),
    (People, "what is", "'s population"),
    (People, "how many people live|are|lived|reside|there in", ""),
    (People, "how many people are there in", ""),
    (People, "how many people does|do", "have"),
    (People, "how many inhabitants|residents|citizens does|do", "have"),
    (People, "how many inhabitants|residents|citizens are [there] in", ""),
    (People, "how big|large is the population of", ""),
    (In, "what|which country|continent|state|province|region|county is", "in|located [in]"),
    (In, "what|which part|region of the world is", "in|located [in]"),
    (In, "in what|which part|region of the world is", "[located]"),
    (In, "in what|which country|continent|state would|can|could you|we|i find", ""),
    (In, "what|which country|continent|state would|can|could you|we|i find", "in"),
    (In, "where did", "take place|happen"),
    (In, "where was|were", "held|fought"),
    (In, "what|which country did", "take place in"),
];
/// Asked last, because "where is my lamp" and "where is bread kept" look the same.
const PLACE: [(Asked, &str, &str); 5] = [
    (In, "in what|which country|continent|state|province|region|county is", "located"),
    (In, "in what|which country|continent|state|province|region|county is", ""),
    (In, "where in the world is", ""),
    (In, "where is|are", "located|situated"),
    (In, "where is|are", ""),
];

/// Said before a question without changing it.
const BEFORE: [&str; 22] = [
    "hey", "hi", "so", "ok", "okay", "and", "but", "well", "please", "also", "can you tell me", "could you tell me", "can you please tell me", "please tell me", "tell me", "do you know",
    "do you happen to know", "i would like to know", "i want to know", "i wonder", "remind me", "any idea",
];
const AFTER: [&str; 17] = ["though", "then", "called", "on a map", "on the map", "in the world", "in what state", "in what country", "at the moment", "please", "exactly", "again", "originally", "thanks", "today", "now", "do you know"];
/// More words than the longest title asked for.
const LONGEST: usize = 14;

/// How many of the `words` the start of a shape takes.
fn starts(shape: &str, words: &[&str]) -> Option<usize> {
    fn walk(parts: &[&str], words: &[&str], taken: usize) -> Option<usize> {
        let Some((part, rest)) = parts.split_first() else { return Some(taken) };
        let inner = part.strip_prefix('[').and_then(|p| p.strip_suffix(']'));
        let fits = words.first().is_some_and(|w| inner.unwrap_or(part).split('|').any(|c| c == *w));
        let took = if fits { walk(rest, &words[1..], taken + 1) } else { None };
        took.or_else(|| inner.and_then(|_| walk(rest, words, taken)))
    }
    let parts: Vec<&str> = shape.split(' ').filter(|p| !p.is_empty()).collect();
    walk(&parts, words, 0)
}

/// The start of the words that a shape's end leaves over, when it fits the end of the line.
fn ends(shape: &str, words: &[&str]) -> Option<usize> {
    if shape.is_empty() {
        return Some(words.len());
    }
    (1..words.len()).find(|&at| starts(shape, &words[at..]) == Some(words.len() - at))
}

/// The name between a shape's start and end (`a|b` either word, `[a]` may be left out), of
/// any length up to the longest title: "who is {the lead singer of the mountain goats}".
pub fn between(words: &[&str], before: &str, after: &str) -> Option<String> {
    let from = starts(before, words)?;
    let name = &words[from..];
    let name = &name[..ends(after, name)?];
    (!name.is_empty() && name.len() <= LONGEST).then(|| name.join(" "))
}

/// What a line asks a record for, and the name as it was typed but in small letters.
pub fn read(line: &str) -> Option<(Asked, String)> {
    let text = normalise(line).replace(',', " ").replace("whats ", "what is ").replace("whos ", "who is ").replace("when's ", "when is ");
    let mut text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    while let Some(rest) = BEFORE.iter().find_map(|b| text.strip_prefix(b)?.strip_prefix(' ')) {
        text = rest.to_string();
    }
    while let Some(rest) = AFTER.iter().find_map(|a| text.strip_suffix(a)?.strip_suffix(' ')) {
        text = rest.to_string();
    }
    let words: Vec<&str> = text.split(' ').collect();
    SHAPES.iter().chain(&PLACE).find_map(|&(asked, before, after)| {
        let from = starts(before, &words)?;
        let owner = after.strip_prefix("'s ");
        let name = &words[from..];
        let name = &name[..ends(owner.unwrap_or(after), name)?];
        if name.is_empty() || name.len() > LONGEST {
            return None;
        }
        let name = name.join(" ");
        let name = match owner {
            Some(_) => name.strip_suffix("'s").or_else(|| name.strip_suffix('\''))?.to_string(),
            None => name,
        };
        Some((asked, name))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_is_asked_and_of_whom() {
        for (line, asked, name) in [
            ("When was Ada Blick born?", Born, "ada blick"),
            ("in which year was Ada Blick born", Born, "ada blick"),
            ("What is Ada Blick's birthday?", Born, "ada blick"),
            ("Hey, do you know when Ada Blick was born?", Born, "ada blick"),
            ("when did Ada Blick die?", Died, "ada blick"),
            ("Where was Ada Blick born", BornIn, "ada blick"),
            ("When was the Wug Company founded?", Founded, "the wug company"),
            ("When was Wug Castle built?", Founded, "wug castle"),
            ("what year was To Wug a Dax written in", Founded, "to wug a dax"),
            ("When was the Dax Lady painted?", Founded, "the dax lady"),
            ("Do you know when the Wug Bridge was built?", Founded, "the wug bridge"),
            ("who founded Wug & Co?", Founder, "wug co"),
            ("Who is the founder of Wug?", Founder, "wug"),
            ("who are Wug's founders", Founder, "wug"),
            ("Who wrote The Lion, the Witch and the Wardrobe?", Author, "the lion the witch and the wardrobe"),
            ("who wrote the novel To Wug a Dax", Author, "to wug a dax"),
            ("who is the author of To Wug a Dax", Author, "to wug a dax"),
            ("What did Ada Blick write?", Wrote, "ada blick"),
            ("What books has Ada Blick written?", Wrote, "ada blick"),
            ("What is the capital of Zorbia?", Capital, "zorbia"),
            ("what's Zorbia's capital?", Capital, "zorbia"),
            ("Whats the capital city of Zorbia please", Capital, "zorbia"),
            ("What country is Daxton the capital of?", CapitalOf, "daxton"),
            ("What is the population of New Zorbia?", People, "new zorbia"),
            ("How many people live in Daxton?", People, "daxton"),
            ("How many people are there in Daxton?", People, "daxton"),
            ("What country is Daxton in?", In, "daxton"),
            ("in which country is Daxton?", In, "daxton"),
            ("Which region of the world is Daxton in?", In, "daxton"),
            ("in what country would you find Mount Wug", In, "mount wug"),
            ("Where did the Battle of Daxton take place?", In, "the battle of daxton"),
            ("where is Daxton located on a map", In, "daxton"),
            ("what is the name of the author of To Wug a Dax", Author, "to wug a dax"),
            ("what state has Daxton as its capital", CapitalOf, "daxton"),
            ("Where is Daxton located?", In, "daxton"),
        ] {
            let got = read(line);
            assert_eq!(got, Some((asked, name.to_string())), "{line}");
        }
    }

    #[test]
    fn leaves_other_questions_alone() {
        for line in ["what is bread", "when is dinner", "who are you", "what is the capital", "why was it born", "how many legs does a cat have", "what is a population", "who wrote", "is Zorbia a country"] {
            assert_eq!(read(line), None, "{line}");
        }
    }
}
