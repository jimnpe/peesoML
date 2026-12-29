//! Abbreviations and technical names (`dictionary`'s `abbr` and `tech` senses). Several meanings
//! are listed, the computing ones first, and one can be picked; none of them is given as the only
//! one. Without a computing meaning that is said, so that a look-up can be offered. What was typed
//! in capitals isn't answered with an ordinary word or with ConceptNet, and no letter is cut off it.

use dictionary::{Sense, TECH, shorten};

use super::as_typed;
use crate::intent::{Intent, classify, normalise};
use crate::safe::asked_meaning;
use crate::{Answerer, Credit, Reply, Tier};

/// How a definition that is short for something starts.
const SAID: [&str; 3] = ["initialism of ", "abbreviation of ", "acronym of "];
/// Most meanings listed: the computing one and three others.
const LISTED: usize = 4;

#[derive(Clone)]
struct Meaning {
    /// What it stands for; its definition when no sense says what it is short for.
    said: String,
    gloss: Option<String>,
    expands: bool,
    sense: Sense,
}

/// The meanings of the abbreviation asked last, for "the computing one" and "what else".
pub(crate) struct Listed {
    word: String,
    credit: String,
    meanings: Vec<Meaning>,
    told: usize,
}

/// Written with capitals or digits past its first letter ("DHCP", "IPv6").
fn written(word: &str) -> bool {
    word.chars().skip(1).any(|c| c.is_uppercase() || c.is_ascii_digit())
}

/// `x` was typed as an abbreviation is, in a line that isn't all capitals. Then the word it was
/// typed as is meant: "CPUs" is the plural of "CPU", and nothing else is cut off.
fn capitals(line: &str, x: &str) -> Option<String> {
    let typed = as_typed(line, x);
    let digit = typed.chars().any(|c| c.is_ascii_digit()) && typed.chars().any(char::is_alphabetic);
    let big = typed.chars().filter(|c| c.is_uppercase()).count() >= 2;
    if !(big || digit) || !line.chars().any(char::is_lowercase) {
        return None;
    }
    let stem = typed.strip_suffix('s').filter(|s| !s.chars().any(char::is_lowercase));
    Some(stem.unwrap_or(typed).to_string())
}

/// What an expansion says besides the name: "Name (gloss)", "Name, a kind of …".
fn parts(rest: &str) -> (String, Option<String>) {
    let rest = rest.trim_end_matches('.');
    if let Some(open) = rest.strip_suffix(')').and_then(|r| r.rfind(" (")) {
        let gloss = &rest[open + 2..rest.len() - 1];
        // "Inexpensive (or Independent) Disks" is part of the name; a gloss comes at the end.
        if gloss.contains(' ') {
            return (rest[..open].to_string(), Some(gloss.to_string()));
        }
    }
    let at = ["; ", ": ", ", a ", ", an ", ", the "].iter().filter_map(|e| rest.find(e)).min();
    at.map_or((rest.to_string(), None), |i| (rest[..i].to_string(), Some(rest[i + 2..].to_string())))
}

/// "a", "a or b", "a, b, or c".
fn either(all: &[String]) -> String {
    match all {
        [one] => one.clone(),
        [a, b] => format!("{a} or {b}"),
        _ => format!("{}, or {}", all[..all.len() - 1].join(", "), all[all.len() - 1]),
    }
}

impl Answerer {
    fn may_say(&self, s: &Sense) -> bool {
        self.shown(s) && self.worded(s).is_some()
    }

    fn exact_all(&self, x: &str) -> Vec<Sense> {
        self.knowledge.dictionaries.iter().flat_map(|d| d.exact(x)).filter(|s| s.pos != dictionary::NAME && self.may_say(s)).collect()
    }

    /// What `x` stands for, when it is an abbreviation that is meant here: typed as one, or with no
    /// ordinary meaning.
    fn meanings_of(&self, x: &str, line: &str) -> Option<Listed> {
        let typed = capitals(line, x);
        let key = typed.as_ref().map_or_else(|| x.to_string(), |t| t.to_lowercase());
        let found = self.knowledge.dictionaries.iter().map(|d| (d.shorts(&key).into_iter().filter(|s| self.may_say(s)).collect::<Vec<_>>(), &d.credit));
        let found: Vec<(Vec<Sense>, &String)> = found.filter(|(s, _)| !s.is_empty()).collect();
        let credit = found.first()?.1.clone();
        let shorts: Vec<Sense> = found.into_iter().flat_map(|(s, _)| s).collect();
        let words = self.exact_all(&key);
        // "usb: a USB flash drive" is the abbreviation's own word, not another one.
        let ordinary = words.iter().any(|s| s.word == s.word.to_lowercase() && !s.definition.contains(&s.word.to_uppercase()));
        if ordinary && typed.is_none() {
            return None;
        }
        let expands = shorts.iter().any(|s| SAID.iter().any(|p| s.definition.starts_with(p)));
        let mut meanings: Vec<Meaning> = Vec::new();
        let plain = |t: &str| t.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect::<String>();
        for sense in shorts {
            let rest = SAID.iter().find_map(|p| sense.definition.strip_prefix(p));
            let (said, gloss) = match rest {
                Some(rest) => parts(rest),
                None if expands => continue,
                None => (sense.definition.trim_end_matches('.').to_string(), None),
            };
            if !meanings.iter().any(|m| plain(&m.said) == plain(&said)) {
                meanings.push(Meaning { said, gloss, expands, sense });
            }
        }
        meanings.sort_by_key(|m| m.sense.pos != TECH);
        let word = meanings.first()?.sense.word.clone();
        // One meaning that isn't of computing, of a name the first kind of dictionary defines
        // itself ("WHO", "NASA"): its definition says it.
        let defined = words.iter().any(|s| s.word != s.word.to_lowercase());
        if defined && meanings.len() == 1 && meanings[0].sense.pos != TECH {
            return None;
        }
        Some(Listed { word, credit, meanings, told: 0 })
    }

    /// "X stands for Y, what it is."
    fn stands(&self, word: &str, m: &Meaning) -> String {
        if !m.expands {
            return self.templates.say("means", &[("x", word), ("y", shorten(&m.said))]);
        }
        let own = || self.exact_all(&m.said.to_lowercase()).first().and_then(|s| self.worded(s)).map(|w| w.0);
        let gloss = m.gloss.clone().or_else(own);
        let long = gloss.map_or_else(|| m.said.clone(), |g| format!("{}, {}", m.said, g.trim_end_matches('.')));
        self.templates.say("means_stands", &[("x", word), ("y", shorten(&long))])
    }

    fn meant_reply(&mut self, text: String, listed: &Listed, x: &str, tier: Tier) -> Reply {
        let senses: Vec<Sense> = listed.meanings.iter().take(LISTED).map(|m| m.sense.clone()).collect();
        self.defined = (listed.word.to_lowercase(), Vec::new());
        let mut reply = self.defined_reply(text, &senses, &listed.credit, x);
        (reply.intent, reply.tier) = (Intent::WhatIs(x.to_string()), tier);
        reply
    }

    /// What an abbreviation stands for.
    pub(super) fn abbreviation(&mut self, x: &str, line: &str) -> Option<Reply> {
        if x.contains(' ') || self.net.find(x).is_some() {
            return None;
        }
        let mut listed = self.meanings_of(x, line)?;
        let (word, first) = (listed.word.clone(), listed.meanings[0].clone());
        listed.told = listed.meanings.len().min(LISTED);
        let shown = &listed.meanings[..listed.told];
        let tech = |m: &Meaning| m.sense.pos == TECH;
        let (text, tier) = if !tech(&first) {
            let all: Vec<String> = shown.iter().map(|m| m.said.clone()).collect();
            (self.templates.say("means_not_computing", &[("x", &word), ("y", &either(&all))]), Tier::DontKnow)
        } else if listed.meanings.len() == 1 {
            (self.stands(&word, &first), Tier::Plain)
        } else {
            let all: Vec<String> = shown.iter().map(|m| if tech(m) { format!("{} (computing)", m.said) } else { m.said.clone() }).collect();
            let name = if first.expands { "means_can_stand" } else { "means_can" };
            (self.templates.say(name, &[("x", &word), ("y", &either(&all))]), Tier::Plain)
        };
        let reply = self.meant_reply(text, &listed, x, tier);
        self.listed = Some(listed);
        Some(reply)
    }

    /// The list, while the last answer was about it.
    fn current(&self) -> Option<&Listed> {
        let last = self.last_facts.first()?.from.to_lowercase();
        self.listed.as_ref().filter(|l| l.word.to_lowercase() == last)
    }

    /// "The computing one", "the second one", "the Radio Canada meaning" after a list.
    pub(super) fn picked(&mut self, line: &str) -> Option<Reply> {
        let t = normalise(line);
        let mut rest = t.as_str();
        for before in ["and ", "what about ", "how about ", "i mean ", "the "] {
            rest = rest.strip_prefix(before).unwrap_or(rest);
        }
        let rest = rest.strip_suffix(" please").unwrap_or(rest);
        let named = rest.strip_suffix(" one").or_else(|| rest.strip_suffix(" meaning"))?;
        let listed = self.current()?;
        let at = match named {
            "computing" | "computer" | "computers" | "tech" | "technical" => listed.meanings.iter().position(|m| m.sense.pos == TECH),
            "first" => Some(0),
            "second" => Some(1),
            "third" => Some(2),
            "fourth" => Some(3),
            "last" => listed.told.checked_sub(1),
            _ => listed.meanings.iter().position(|m| named.len() > 3 && normalise(&m.said).contains(named)),
        }?;
        let m = listed.meanings.get(at)?.clone();
        let text = self.stands(&listed.word, &m);
        let again = Listed { word: listed.word.clone(), credit: listed.credit.clone(), meanings: listed.meanings.clone(), told: listed.told };
        let x = again.word.to_lowercase();
        Some(self.meant_reply(text, &again, &x, Tier::Plain))
    }

    /// "What else can it mean?" after a list: the meanings not yet listed.
    pub(super) fn more_meant(&mut self, x: &str) -> Option<Reply> {
        let mut listed = self.listed.take().filter(|l| l.word.to_lowercase() == x.to_lowercase())?;
        let next: Vec<String> = listed.meanings.iter().skip(listed.told).take(3).map(|m| m.said.clone()).collect();
        if next.is_empty() {
            let name = if listed.meanings.len() > 1 { "means_no_more" } else { "means_only" };
            let text = self.templates.say(name, &[("x", &listed.word)]);
            self.listed = Some(listed);
            return Some(Reply { text, facts: Vec::new(), intent: Intent::Worked, tier: Tier::Plain });
        }
        listed.told += next.len();
        let text = self.templates.say("means_also", &[("x", &listed.word), ("y", &next.join(". Or: "))]);
        let reply = self.meant_reply(text, &listed, x, Tier::Plain);
        self.listed = Some(listed);
        Some(reply)
    }

    /// "What is X?" about an abbreviation, or about anything typed in capitals: before any fact.
    pub(super) fn abbreviated(&mut self, line: &str) -> Option<Reply> {
        let x = asked_meaning(line).or_else(|| normalise(line).strip_prefix("define ").map(crate::intent::phrase)).or_else(|| match classify(line) {
            Intent::WhatIs(x) => Some(x),
            _ => None,
        })?;
        if x.contains(' ') {
            return None;
        }
        if let Some(r) = self.abbreviation(&x, line) {
            return Some(r);
        }
        let typed = capitals(line, &x)?;
        let words = self.exact_all(&typed.to_lowercase());
        // A dictionary's own name or abbreviation ("NASA", "UK").
        if words.iter().any(|s| s.word != s.word.to_lowercase()) {
            return self.define(&typed.to_lowercase(), line, false);
        }
        let none = Intent::WhatIs(x);
        // What a pack, Wikidata or a page says stays; ConceptNet knows only the word.
        if let Ok(r) = self.answer_unchecked(line)
            && r.tier != Tier::DontKnow
            && r.facts.iter().flat_map(|f| &f.credits).any(|c| !c.starts_with("ConceptNet"))
        {
            return Some(r);
        }
        (self.last, self.last_facts) = (Credit::NoFacts, Vec::new());
        let Some((s, (definition, _))) = words.iter().find_map(|s| self.worded(s).map(|w| (s.clone(), w))) else { return Some(self.dont_know(none)) };
        let text = self.templates.say("means_only_word", &[("x", &s.word), ("y", shorten(definition.trim_end_matches('.')))]);
        let credit = self.knowledge.dictionaries.iter().find(|d| !d.exact(&s.word).is_empty()).map(|d| d.credit.clone()).unwrap_or_default();
        let mut reply = self.defined_reply(text, &[s], &credit, &typed);
        (reply.intent, reply.tier) = (none, Tier::DontKnow);
        Some(reply)
    }

    /// How a reply names `word`: as typed with capitals, else with the capitals the dictionaries
    /// give an abbreviation or technical name ("DHCP"). A word that is also an ordinary one
    /// ("who", "do") stays as typed.
    pub(super) fn named(&self, line: &str, word: &str) -> String {
        let said = as_typed(line, word);
        if said.chars().skip(1).any(char::is_uppercase) {
            return said.to_string();
        }
        let senses: Vec<Sense> = self.knowledge.dictionaries.iter().flat_map(|d| d.senses(word).into_iter().chain(d.shorts(word))).collect();
        let ordinary = senses.iter().any(|s| !s.is_short() && s.word == s.word.to_lowercase() && !s.definition.contains(&s.word.to_uppercase()));
        let own = senses.iter().find(|s| !ordinary && written(&s.word) && s.word.eq_ignore_ascii_case(word));
        own.map_or_else(|| said.to_string(), |s| s.word.clone())
    }

    /// A reply with facts about `x` names it so: "Dns is …" from a pack reads "DNS is …".
    pub(crate) fn with_capitals(&self, reply: &mut Reply, line: &str, x: &str) {
        let asked = matches!(reply.intent, Intent::WhatIs(_) | Intent::UsedFor(_) | Intent::Where(_) | Intent::Effects(_) | Intent::CausesOf(_));
        if x.contains(' ') || !asked || !reply.facts.iter().any(|f| f.from.eq_ignore_ascii_case(x)) {
            return;
        }
        // What the first dictionary with the word writes only with capitals is meant here:
        // "cpu is a processor" is about the CPU, whatever else another one has under "cpu".
        let first = self.knowledge.dictionaries.iter().map(|d| d.senses(x)).find(|s| !s.is_empty()).unwrap_or_default();
        let own = first.iter().find(|s| written(&s.word) && s.word.eq_ignore_ascii_case(x));
        let proper = match own.filter(|_| first.iter().all(|s| written(&s.word))) {
            Some(s) => s.word.clone(),
            None => self.named(line, x),
        };
        if !written(&proper) {
            return;
        }
        let mut out = String::new();
        let mut rest = reply.text.as_str();
        while !rest.is_empty() {
            let word = rest.find(|c: char| !c.is_alphanumeric()).unwrap_or(rest.len());
            out.push_str(if rest[..word].eq_ignore_ascii_case(x) { &proper } else { &rest[..word] });
            let after = rest[word..].find(char::is_alphanumeric).map_or(rest.len(), |n| word + n);
            out.push_str(&rest[word..after]);
            rest = &rest[after..];
        }
        reply.text = out;
    }
}
