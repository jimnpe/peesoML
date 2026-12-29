//! What to look up for a question left unanswered. The name comes whole from the question, in
//! the capitals it was typed with, whether peesoML knows it or not: never one known word of it.
//! A follow-up's "it" or "he" is worked out first (the question asked in full, see `lean`); when
//! nothing fits, it asks which one rather than look up "founded". A verb or a leftover word is
//! never looked up.

use understand::question;
use understand::records;
use understand::research::{SMALL, named, title_case};
use understand::spans;
use understand::text::{normalise, words};

use crate::only_name::{bare, nameable};
use crate::turn::{NO_CONCEPT, question_of};
use crate::{Answerer, Reply};

/// Words that stand for something said before.
const POINTERS: [&str; 16] = ["it", "its", "he", "him", "his", "she", "her", "hers", "they", "them", "their", "theirs", "this", "that", "there", "one"];
/// Words that belong to the person, not to a concept.
const OWN: [&str; 7] = ["my", "our", "your", "mine", "yours", "ours", "myself"];
/// Words that start a question and so have a capital anyway.
const OPENING: [&str; 14] = ["who", "what", "when", "where", "which", "why", "how", "is", "are", "was", "were", "do", "does", "tell"];

/// What a question left unanswered asks to be looked up.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    /// `name` in lower case (what facts are kept under), `typed` as the user wrote it, and the
    /// question in full, with the name in place of "it".
    Name { name: String, typed: String, question: String },
    /// "It" stands for nothing said before: which one is meant has to be asked.
    Unclear(String),
    /// No name can be told apart in the question: who or what is meant has to be asked.
    Which,
    /// Nothing to look up: the line asks nothing, or about the user's own things.
    Nothing,
    /// Asks what is never told: where a living person was born.
    Private,
}

/// The words of the line, with the capitals and inner marks as typed ("McRae", "AC/DC").
fn typed_words(line: &str) -> Vec<String> {
    line.split_whitespace().map(|w| w.trim_matches(|c: char| !c.is_alphanumeric()).to_string()).filter(|w| !w.is_empty()).collect()
}

/// `name` as it stands in the line: "tate mcrae" in "who is Tate McRae?" is "Tate McRae".
pub fn as_typed(line: &str, name: &str) -> String {
    let want = words(name);
    let have = typed_words(line);
    let low: Vec<String> = have.iter().map(|w| normalise(w)).collect();
    (0..have.len()).find(|&i| low.len() >= i + want.len() && low[i..i + want.len()] == want[..]).map_or_else(|| name.to_string(), |i| have[i..i + want.len()].join(" "))
}

/// The runs of words written with capitals, past the word that opens the line, with a number
/// that goes with them: "is it true that Ada Blick wrote it?" → "Ada Blick", "when did Saints Row 2
/// come out?" → "Saints Row 2". The first word of the line counts only when the next one has a
/// capital too ("Under what name …" names nothing), and "Harry Potter's" is "Harry Potter".
/// A word that only joins others ("of", "the"), or points at something said before.
pub(crate) fn is_small(w: &str) -> bool {
    SMALL.contains(&w) || POINTERS.contains(&w) || NO_CONCEPT.contains(&w) || ["is", "are", "was", "were", "and", "or", "by", "with", "from"].contains(&w)
}

pub(crate) fn capitalised(line: &str) -> Vec<String> {
    let w = typed_words(line);
    let cap = |x: &String| x.chars().next().is_some_and(char::is_uppercase) && x != "I";
    let digits = |x: &String| x.chars().all(|c| c.is_ascii_digit());
    let mut runs: Vec<Vec<String>> = Vec::new();
    let mut run: Vec<String> = Vec::new();
    for (i, x) in w.iter().enumerate() {
        let next = w.get(i + 1);
        let inside = !run.is_empty() && SMALL.contains(&x.as_str()) && next.is_some_and(|n| cap(n) || digits(n));
        let first = i == 0 && (OPENING.contains(&x.to_lowercase().as_str()) || !next.is_some_and(cap));
        if cap(x) && !first || inside || !run.is_empty() && digits(x) {
            run.push(x.clone());
        } else if !run.is_empty() {
            runs.push(std::mem::take(&mut run));
        }
    }
    runs.push(run);
    let own = |r: &mut Vec<String>| {
        if let Some(l) = r.last_mut() {
            *l = l.trim_end_matches("'s").trim_end_matches("’s").to_string();
        }
    };
    runs.into_iter().filter(|r| !r.is_empty()).map(|mut r| {
        own(&mut r);
        r.join(" ")
    }).collect()
}

fn pointer(x: &str) -> Option<&'static str> {
    POINTERS.iter().find(|p| **p == x).copied()
}

impl Answerer {
    /// What a question that has no answer asks to look up. `typed`: the line as typed.
    pub fn target(&self, typed: &str, reply: &Reply) -> Target {
        let line = normalise(typed);
        let full = self.read.clone().unwrap_or_else(|| line.clone());
        if self.subject_is_own(&line) || self.net.find(&line).is_some() {
            return Target::Nothing;
        }
        if let Some((records::Asked::BornIn, x)) = records::read(&full)
            && self.living(&x)
        {
            return Target::Private;
        }
        // The first rule that finds a name: "who" or "what" is none.
        let real = |x: &String| !x.is_empty() && !["who", "what", "which", "whom"].contains(&x.as_str());
        let ruled = question_of(&reply.intent).map(|q| q.x).filter(real);
        let ruled = ruled.or_else(|| records::read(&full).map(|r| r.1).filter(real)).or_else(|| named(&full).filter(real)).or_else(|| question::read(&full).map(|q| q.x).filter(real));
        // The names typed with capitals come first: the longest that can name a page, the last
        // of two as long ("the CEO of Apple" is on Apple's page).
        // A follow-up asked again with the name it leans on is about that name.
        if full != line
            && words(&line).iter().any(|w| pointer(w).is_some())
            && let Some(x) = self.leaned_on(&full).filter(|x| self.can_look_up(x))
        {
            return self.name(&full, &x, &full);
        }
        // "What cars does X make?" is about X, never about cars.
        if let Some(x) = self.kind_subject(&full) {
            return self.name(typed, &x, &full);
        }
        // A follow-up's own words may have none: "what is the largest city in it?" after Canada.
        let typed = if capitalised(typed).is_empty() && self.read.is_some() { full.as_str() } else { typed };
        let runs: Vec<String> = capitalised(typed).into_iter().filter(|r| self.can_look_up(&normalise(r))).collect();
        let longest = runs.iter().map(|r| words(r).len()).max().unwrap_or(0);
        let cap = runs.into_iter().rev().find(|r| words(r).len() == longest);
        if let Some(c) = &cap
            && ruled.as_ref().is_none_or(|x| pointer(x).is_none())
        {
            return self.name(typed, &normalise(c), &full);
        }
        if let Some(x) = ruled {
            // "Is it true that Ada Blick wrote it?": the name typed with capitals is meant.
            let inside = || words(&x).iter().find_map(|w| pointer(w)).filter(|_| self.is_unknown(&x));
            match (pointer(&x).or_else(inside), &cap) {
                (Some(_), Some(c)) if pointer(&x).is_none() => return self.name(typed, &normalise(c), &full),
                (Some(p), _) => return Target::Unclear(p.to_string()),
                (None, _) => {}
            }
            if !NO_CONCEPT.contains(&x.as_str()) {
                let known = |x: &str| !self.is_unknown(x);
                let x = bare(&self.owner(&bare(&x, &known)), &known);
                if self.can_look_up(&x) {
                    return if known(&x) || nameable(&x) { self.name(typed, &x, &full) } else { Target::Which };
                }
            }
        }
        if let Some(x) = cap {
            return self.name(typed, &normalise(&x), &full);
        }
        if let Some(p) = words(&full).iter().find_map(|w| pointer(w)) {
            return Target::Unclear(p.to_string());
        }
        let known = |s: &String| !s.split(' ').any(|w| self.mistyped(w)) && self.can_look_up(s) && (self.knowledge.names(s, true) || self.knowledge.dictionaries.iter().any(|d| !d.exact(s).is_empty()));
        let best = spans::spans(&full).into_iter().filter(known).max_by_key(|s| (s.split(' ').count(), s.len()));
        best.map_or(Target::Nothing, |x| self.name(typed, &x, &full))
    }

    /// The name a short line gives, when it was asked for: in small letters, and as typed.
    pub fn bare_name(&self, line: &str) -> Option<(String, String)> {
        let typed = line.trim().trim_end_matches(['.', '!', '?']);
        let low = normalise(typed);
        let low = ["i mean ", "i meant ", "it is ", "about "].iter().find_map(|p| low.strip_prefix(p)).unwrap_or(&low).to_string();
        let asks = crate::only_name::sentence(&as_typed(typed, &low)) || crate::told::is_question(typed) || understand::talk::read(typed).is_some() || understand::talk::yes_no(typed).is_some();
        (!asks && !self.subject_is_own(&low) && nameable(&low) && self.can_look_up(&low) && self.net.find(&low).is_none()).then(|| (low.clone(), as_typed(typed, &low)))
    }

    /// A word taken for part of how something is asked: an adverb, or a slip in a word of the
    /// grammar. A name or word a source has is neither a slip nor to be left out.
    pub(crate) fn mistyped(&self, w: &str) -> bool {
        spans::adverb(w) || spans::slip(w) && !self.is_word(w)
    }

    fn is_word(&self, w: &str) -> bool {
        !self.is_unknown(w) || self.knowledge.dictionaries.iter().any(|d| !d.exact(w).is_empty())
    }

    /// X in "what cars does X make?": the longest name a source has right after "does", or the
    /// words before the last one. `None` for "what cars can I buy?", where the kind is the thing.
    pub(crate) fn kind_subject(&self, line: &str) -> Option<String> {
        let mut w = understand::kind_asked::asked_about(line)?;
        if ["a", "an", "the", "some"].contains(&w.first()?.as_str()) {
            w.remove(0);
        }
        let nobody = ["i", "you", "we", "people", "someone", "somebody", "one", "there", "it", "they", "he", "she", "this", "that", "these", "those"];
        if w.len() < 2 || nobody.contains(&w[0].as_str()) {
            return None;
        }
        let known = (1..w.len()).rev().map(|n| w[..n].join(" ")).find(|x| self.is_word(x) && self.can_look_up(x));
        let cut = w[..w.len() - 1].iter().skip(1).position(|x| ["in", "on", "at", "for", "from", "with", "to", "of"].contains(&x.as_str())).map_or(w.len() - 1, |i| i + 1);
        known.or_else(|| Some(w[..cut].join(" ")).filter(|x| self.can_look_up(x)))
    }

    fn name(&self, typed: &str, x: &str, full: &str) -> Target {
        let x = x.trim().to_string();
        Target::Name { typed: as_typed(typed, &x), question: full.to_string(), name: x }
    }

    /// "My tax rate", "what did I say": no page can answer it.
    fn subject_is_own(&self, line: &str) -> bool {
        let w = words(line);
        w.iter().any(|w| OWN.contains(&w.as_str())) || w.windows(2).any(|p| p[1] == "i" && ["am", "did", "have", "was"].contains(&p[0].as_str()))
    }

    /// Whether a record has `x` as someone born in the last 115 years who hasn't died. Facts that
    /// aren't told count here (`Item::known`): a death or birth from Wikidata is never said, but
    /// still shows who isn't living.
    fn living(&self, x: &str) -> bool {
        let year = |v: &str| v.rsplit(' ').next().and_then(|y| y.parse::<i64>().ok());
        let now = i64::from(understand::calendar::Moment::now().date.y);
        let item = self.knowledge.almanacs.iter().find_map(|a| a.find(x).into_iter().next().map(|f| f.1));
        item.is_some_and(|i| i.known(almanac::Prop::Died).is_empty() && i.known(almanac::Prop::Born).first().and_then(|b| year(&b.value)).is_some_and(|y| now - y < 115))
    }

    fn is_unknown(&self, x: &str) -> bool {
        !self.knowledge.names(x, true) && self.knowledge.almanacs.iter().all(|a| a.find(x).is_empty())
    }

    /// The thing a role belongs to: "the lead singer of the mountain goats" is on the page of
    /// "the mountain goats", "the largest city in turkey" on the page of "turkey", unless the
    /// whole is a name ("the bank of england").
    fn owner(&self, x: &str) -> String {
        let mut x = x.to_string();
        while let Some((_, rest)) = [" of ", " in ", " for "].iter().find_map(|o| x.split_once(o)).filter(|_| self.is_unknown(&x)) {
            x = rest.to_string();
        }
        x
    }

    /// Whether `x` can name a page: not a verb, an adverb or a word that only joins others.
    pub(crate) fn can_look_up(&self, x: &str) -> bool {
        let w = words(x);
        if w.is_empty() || w.iter().all(|w| NO_CONCEPT.contains(&w.as_str()) || POINTERS.contains(&w.as_str()) || SMALL.contains(&w.as_str())) {
            return false;
        }
        if w.len() > 1 || !self.is_unknown(x) {
            return true;
        }
        let senses: Vec<_> = self.knowledge.dictionaries.iter().flat_map(|d| d.senses(x)).collect();
        // A word no dictionary has may be a name; one it has only as a verb or adverb isn't.
        senses.is_empty() || senses.iter().any(|s| s.pos.starts_with('n'))
    }

    /// The name as the records know it ("Tate McRae"), when one of them has it.
    pub fn known_name(&self, name: &str) -> Option<String> {
        self.knowledge.almanacs.iter().find_map(|a| a.find(name).into_iter().next().map(|(_, i)| i.name))
    }

    /// The reply with its subject written as the records write it: "Youtube can entertain." →
    /// "YouTube can entertain.", when only the capitals differ and they are mixed.
    pub(crate) fn as_written(&self, reply: &Reply) -> String {
        let x = crate::render::subject(&reply.intent);
        let start = crate::templates::capitalise(x);
        // Only a name written in mixed capitals: "ICE" may be another thing than ice.
        let mixed = |n: &str| n.chars().skip(1).any(char::is_uppercase) && n.chars().any(char::is_lowercase);
        match self.known_name(x).filter(|n| !x.is_empty() && n.to_lowercase() == x && *n != start && mixed(n)) {
            Some(n) if reply.text.starts_with(&start) => format!("{n}{}", &reply.text[start.len()..]),
            _ => reply.text.clone(),
        }
    }

    /// The name as a reply says it: as the records write it, else as typed when it has
    /// capitals, else with capitals unless the dictionary writes it in lower case.
    pub fn shown_name(&self, name: &str, typed: &str) -> String {
        if let Some(n) = self.known_name(name) {
            return n;
        }
        if typed.chars().any(char::is_uppercase) {
            return typed.to_string();
        }
        let common = self.knowledge.dictionaries.iter().any(|d| d.exact(name).iter().any(|s| s.word.chars().all(|c| !c.is_uppercase())));
        if common { typed.to_string() } else { title_case(typed) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_as_typed() {
        assert_eq!(as_typed("who is Tate McRae?", "tate mcrae"), "Tate McRae");
        assert_eq!(as_typed("who is tate mcrae?", "tate mcrae"), "tate mcrae");
        assert_eq!(as_typed("what is AC/DC?", "ac dc"), "ac dc");
        assert_eq!(capitalised("Is it true that Ada Blick wrote it?"), ["Ada Blick"]);
        assert_eq!(capitalised("who is the Bank of England?"), ["Bank of England"]);
        assert!(capitalised("What is love?").is_empty());
        assert_eq!(capitalised("can I ask about Zorbia"), ["Zorbia"]);
        assert_eq!(capitalised("Under what name did Jay-Z start rapping?"), ["Jay-Z"]);
        assert_eq!(capitalised("In what year was the original PlayStation released?"), ["PlayStation"]);
        assert_eq!(capitalised("Who is Harry Potter's best friend?"), ["Harry Potter"]);
        assert_eq!(capitalised("When was Saints Row 2 released?"), ["Saints Row 2"]);
        assert_eq!(capitalised("What is J. K. Rowling's real name?"), ["J K Rowling"]);
        assert_eq!(capitalised("Who won the Presidential Election of 1816?"), ["Presidential Election of 1816"]);
    }
}
