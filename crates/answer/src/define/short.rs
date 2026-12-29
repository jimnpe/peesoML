//! Abbreviations and technical names: said with their capitals and as what they stand for, the
//! computing meaning first when the chat is about computers. A word stays the word unless it is
//! written as the abbreviation is.

use dictionary::{Sense, TECH, shorten};

use super::as_typed;
use crate::{Answerer, Intent, Reply};
use crate::sense_pool::content_words;

/// How a definition that is short for something starts.
const SAID: [&str; 3] = ["initialism of ", "abbreviation of ", "acronym of "];
/// Words that show a chat is about computers.
const COMPUTERS: [&str; 20] = [
    "computer", "computers", "computing", "network", "networking", "router", "internet", "wifi", "server", "software", "protocol", "linux", "windows", "disk", "drive", "ip", "ethernet", "browser", "cpu", "usb",
];

/// Written with capitals or digits past its first letter ("DHCP", "IPv6"): said that way.
fn written(word: &str) -> bool {
    word.chars().skip(1).any(|c| c.is_uppercase() || c.is_ascii_digit())
}

/// What a definition stands for, and what it says about that besides.
pub(super) fn stands_for(definition: &str) -> Option<&str> {
    SAID.iter().find_map(|s| definition.strip_prefix(s))
}

impl Answerer {
    /// Takes out the abbreviations of an ordinary word ("us") unless it was written as one is.
    /// Else they are what is meant: they go first, the computing ones before the rest in a chat
    /// about computers. Whether there are any that go first.
    pub(super) fn fitting(&self, x: &str, line: &str, senses: &mut Vec<Sense>) -> bool {
        let said = as_typed(line, x);
        // "usb: a USB flash drive" is the abbreviation's own word, not another one.
        let ordinary = senses.iter().any(|s| !s.is_short() && s.word == s.word.to_lowercase() && !s.definition.contains(&s.word.to_uppercase()));
        if ordinary {
            if !senses.iter().any(|s| s.is_short() && s.word == said) {
                senses.retain(|s| !s.is_short());
            }
            return false;
        }
        let computers = self.about_computers(line);
        senses.sort_by_key(|s| (!s.is_short(), computers && s.pos != TECH));
        senses.iter().any(Sense::is_short)
    }

    /// The senses of an abbreviation written just as `x` was, from a later dictionary, when the
    /// first with the word doesn't have it written so ("RAID" where the first has only "raid").
    pub(super) fn written_so(&self, x: &str, line: &str) -> Option<(Vec<Sense>, String)> {
        let said = as_typed(line, x);
        let exact = |s: &Sense| s.word == said;
        if !written(said) || self.dictionary_senses(x).is_some_and(|(senses, _)| senses.iter().any(exact)) {
            return None;
        }
        self.knowledge.dictionaries.iter().find_map(|d| {
            let senses: Vec<Sense> = d.shorts(x).into_iter().filter(exact).collect();
            (!senses.is_empty()).then(|| (senses, d.credit.clone()))
        })
    }

    /// How a reply names `word`: as typed with capitals, else with the capitals the dictionaries
    /// give an abbreviation or technical name ("DHCP"). A word that is also an ordinary one
    /// ("who", "do") stays as typed.
    pub(super) fn named(&self, line: &str, word: &str) -> String {
        let said = as_typed(line, word);
        if said.chars().skip(1).any(char::is_uppercase) {
            return said.to_string();
        }
        let senses: Vec<Sense> = self.knowledge.dictionaries.iter().flat_map(|d| d.all(word)).collect();
        // "usb: a USB flash drive" is the abbreviation's own word, not another one.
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

    fn about_computers(&self, line: &str) -> bool {
        let said = self.defined.1.iter().flat_map(|d| content_words(d)).chain(self.topics.iter().flatten().cloned()).chain(content_words(line));
        said.into_iter().any(|w| COMPUTERS.contains(&w.as_str()))
    }

    /// What follows "stands for": the long name, and what it is when something says.
    pub(super) fn spelled_out(&self, rest: &str) -> String {
        let rest = rest.trim_end_matches('.');
        // "Name (what it is)" is said as "Name, what it is".
        if let Some((name, gloss)) = rest.strip_suffix(')').and_then(|r| r.split_once(" (")) {
            return format!("{name}, {gloss}");
        }
        if rest.contains([',', ';', '(']) {
            return rest.to_string();
        }
        let own = self.dictionary_senses(rest).and_then(|(senses, _)| senses.into_iter().find(|s| !s.is_short()));
        match own.and_then(|s| self.worded(&s)) {
            Some((definition, _)) => format!("{rest}, {}", shorten(definition.trim_end_matches('.'))),
            None => rest.to_string(),
        }
    }
}
