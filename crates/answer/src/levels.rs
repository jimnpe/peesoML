//! What this account and device may be told: a meaning or a fact that may not be said is passed
//! over for the next one that may, and only when nothing is left is it said why there is no answer.

use std::cell::Cell;

use crate::{Answerer, Intent, Reply, Tier};
use almanac::Prop;

/// What a reply says when all it had is withheld.
pub const WITHHELD: &str = "I can't talk about that with the content settings on this account or device.";

/// The longest name looked for, in words.
const NAME_WORDS: usize = 6;

/// Whether a text may be said here.
pub type May = Box<dyn Fn(&str) -> bool + Send>;

/// The content levels as the answerer reads them. Nothing is withheld until `set`.
#[derive(Default)]
pub struct Levels {
    may: Option<May>,
    /// Senses a dictionary marks as adult-factual are withheld too.
    no_adult: bool,
    took: Cell<bool>,
}

impl Levels {
    pub fn set(&mut self, may: May, adult_factual: bool) {
        (self.may, self.no_adult) = (Some(may), !adult_factual);
    }
}

impl Answerer {
    /// Whether `text`, something told about `word`, may be said here.
    pub(crate) fn may_tell(&self, word: &str, text: &str) -> bool {
        let said = format!("{word}: {text}");
        let marked = self.marked(&said);
        let may = !marked && self.levels.may.as_ref().is_none_or(|may| may(&said) || may(&self.without_names(&said)));
        if !may {
            self.levels.took.set(true);
        }
        may
    }

    /// `text` without the names of people and places in it: "Dick Cheney" and the town of Condom
    /// are names, not the listed words. Only a name written with its capital, and only of a
    /// person or a place the almanac has, whose kind may itself be said.
    pub fn without_names(&self, text: &str) -> String {
        let words: Vec<&str> = text.split_whitespace().collect();
        let bare = |w: &str| w.trim_matches(|c: char| !c.is_alphanumeric()).trim_end_matches("'s").trim_end_matches("’s").to_string();
        let mut kept = Vec::new();
        let mut at = 0;
        while at < words.len() {
            let named = (at + 1..=words.len().min(at + NAME_WORDS)).rev().find(|&end| {
                let name = bare(&words[at..end].join(" "));
                name.starts_with(char::is_uppercase) && self.person_or_place(&name)
            });
            match named {
                Some(end) => at = end,
                None => {
                    kept.push(words[at]);
                    at += 1;
                }
            }
        }
        kept.join(" ")
    }

    fn person_or_place(&self, name: &str) -> bool {
        let found = self.knowledge.almanacs.iter().flat_map(|a| a.find(&name.to_lowercase()));
        found.into_iter().any(|(_, i)| i.name == name && (!i.known(Prop::Born).is_empty() || !i.known(Prop::In).is_empty()) && self.levels.may.as_ref().is_none_or(|may| may(&i.kind)))
    }

    /// Whether `text` gives a sense its source marks as adult-factual, where that is withheld. No
    /// exemption opens such a sense.
    pub fn marked(&self, text: &str) -> bool {
        self.levels.no_adult && self.knowledge.dictionaries.iter().any(|d| d.says_adult(text))
    }

    /// Before a line is read.
    pub(crate) fn nothing_taken(&self) {
        self.levels.took.set(false);
    }

    /// No answer only because what there was may not be said: the next meaning of the thing asked
    /// about, and only when nothing is left, why there is no answer.
    pub(crate) fn say_withheld(&mut self, reply: &mut Reply) {
        if reply.tier != Tier::DontKnow || !self.levels.took.get() {
            return;
        }
        let next = match &reply.intent {
            Intent::WhatIs(x) => self.next_meaning(&x.clone()),
            _ => None,
        };
        match next {
            Some(next) => *reply = next,
            None => (reply.text, reply.tier) = (WITHHELD.to_string(), Tier::Plain),
        }
    }
}
