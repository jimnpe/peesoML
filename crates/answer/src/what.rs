//! "What is X?": it is told what X is, never what people link with it (a meta phrase). What the
//! user told and the facts that say what X is come first, then a description, then the
//! dictionary, and only then what a dictionary's facts in a graph say. A sense that may not be
//! the one meant is named as one sense, and nothing at all is said plainly, with a next step.

use std::collections::HashSet;

use storage_mmap::Relation;

use crate::define::as_typed;
use crate::fact::{Fact, merge, rank};
use crate::intent::{Intent, normalise};
use crate::knowledge::priority;
use crate::reply::says_what;
use crate::roles::Role;
use crate::sense_pool::content_words;
use crate::{Answerer, Reply, Tier};

/// How many must have given a meta phrase for it to be said.
const LINKED_BY: u32 = 3;
/// Words no name starts with, after "what is".
const NOT_NAMES: [&str; 22] = ["in", "on", "at", "under", "over", "behind", "beside", "inside", "outside", "near", "with", "without", "for", "from", "to", "of", "wrong", "happening", "going", "there", "up", "new"];
/// How "what is X?" and "who is X?" start, as `normalise` leaves them.
const WHAT: [&str; 6] = ["what is ", "what are ", "what s ", "whats ", "tell me about ", "what do you know about "];
/// Longer than this and X is no name to say back.
const LONG: usize = 6;
const WHO: [&str; 4] = ["who is ", "who was ", "who are ", "who s "];

/// Words a definition of somebody is built on.
const SOMEBODY: [&str; 12] = ["person", "someone", "somebody", "man", "woman", "member", "expert", "specialist", "official", "officer", "people", "force"];

/// Whether a dictionary's definition is of somebody: "a physician who …", "an official of …".
fn somebody(definition: &str) -> bool {
    let start = definition.split_once(") ").filter(|_| definition.starts_with('(')).map_or(definition, |(_, rest)| rest);
    let first = start.split([';', ',', ':', '.']).next().unwrap_or(start);
    let words: Vec<&str> = first.split(' ').collect();
    words.contains(&"who") || words.iter().take(3).any(|w| SOMEBODY.contains(w))
}

/// A meta phrase, a detail's "is a" (a type in some vocabulary), or a fact from a dictionary that
/// doesn't say what its thing is.
fn link(f: &Fact) -> bool {
    f.role == Role::MetaPhrase || f.role == Role::Detail && says_what(f) || f.role == Role::WordDefinition && !says_what(f)
}

impl Answerer {
    /// Asked about outright, a meta phrase is said when several contributors gave it or a second
    /// source agrees, and never about people. "Is X a Y?" and "why" keep every fact.
    pub(crate) fn may_be_said(&self, intent: &Intent, f: &Fact) -> bool {
        if matches!(intent, Intent::IsProperty(..) | Intent::Why(_)) || f.role != Role::MetaPhrase {
            return true;
        }
        // From either end: "a knife can hurt women" is said of a knife and about people.
        f.sources >= LINKED_BY && !self.about_people(&f.from) && !self.about_people(&f.to) && !content_words(&f.to).iter().any(|w| self.knowledge.group(w))
    }

    /// A group, somebody the almanac has a birth of, or a word that is first of all a person.
    fn about_people(&self, x: &str) -> bool {
        let k = &self.knowledge;
        if k.group(x) {
            return true;
        }
        let person = |s: &dictionary::Sense| k.fairness.as_ref().is_some_and(|c| fairness::wording::people(&c.groups, x, &s.definition));
        let first = k.dictionaries.iter().find_map(|d| d.senses(x).into_iter().find(|s| s.pos == "noun"));
        first.is_some_and(|s| somebody(&s.definition) || person(&s)) || k.almanacs.iter().any(|a| a.find(x).first().is_some_and(|(_, i)| !i.known(almanac::Prop::Born).is_empty()))
    }

    /// The links never answer "what is X?"; they only shape which sense is told.
    pub(crate) fn without_links(&mut self, intent: &Intent, ranked: Vec<Fact>) -> Vec<Fact> {
        if !matches!(intent, Intent::WhatIs(_)) {
            // Merged first, so that two sources that agree count as two.
            return merge(ranked).into_iter().filter(|f| self.may_be_said(intent, f)).collect();
        }
        let (links, said) = ranked.into_iter().partition(link);
        self.links = links;
        said
    }

    /// The words of the most telling of the facts and links about `x`, which point at the sense
    /// meant; words it is only "related to" point nowhere.
    fn known(&self, x: &str, facts: &[Fact]) -> HashSet<String> {
        let intent = Intent::WhatIs(x.to_string());
        let all = rank(merge(facts.iter().chain(&self.links).cloned().collect()), &priority(&intent));
        let told = crate::choose(&intent, &all, &self.cfg).0;
        let said = told.iter().filter(|f| f.relation != Relation::RelatedTo);
        said.flat_map(|f| content_words(&f.to)).filter(|w| !x.starts_with(w.as_str())).collect()
    }

    /// Written as a name the almanac knows, and `said` says nothing of that kind of thing:
    /// "Portal" the video game isn't an entrance.
    fn another_thing(&self, x: &str, line: &str, said: &[Fact]) -> bool {
        let Some((_, kind)) = self.almanac_name(x, line) else { return false };
        let kind = content_words(&kind);
        !said.iter().flat_map(|f| content_words(&f.to)).any(|w| kind.contains(&w))
    }

    /// The sense of `d`, named as the one known and not passed off as the one meant.
    fn one_sense(&self, d: &mut Reply) {
        let (word, sense) = (d.facts[0].from.clone(), d.facts[0].to.clone());
        d.text = self.templates.say("means_only_word", &[("x", &word), ("y", dictionary::shorten(sense.trim_end_matches('.')))]);
        d.tier = Tier::DontKnow;
    }

    /// Whether the dictionary's sense in `d` is the one meant: it shares a word with what is
    /// known, or the dictionary is sure by itself: it has the word as it was written (not "ford"
    /// for "Ford"), with one sense or with uses counted, and not as somebody's name too.
    fn fits(&self, d: &Reply, x: &str, line: &str, known: &HashSet<String>) -> bool {
        let (said, word) = (as_typed(line, x), &d.facts[0].from);
        let senses = self.dictionary_senses(x).map_or(Vec::new(), |s| s.0);
        let sure = senses.iter().filter(|s| s.pos == "noun").count() < 2 || senses.iter().any(|s| s.uses > 0);
        let same = *word == said || !said.contains(char::is_uppercase) && word.eq_ignore_ascii_case(x);
        known.is_empty() || !self.also_a_name(x, line) && (same && sure || content_words(&d.facts[0].to).iter().any(|w| known.contains(w)))
    }

    /// An answer made of details or a dictionary's facts in a graph: the dictionary says it
    /// better, where its sense fits them.
    pub(crate) fn better_defined(&mut self, r: Reply, line: &str) -> Reply {
        let Intent::WhatIs(x) = &r.intent else { return r };
        if r.facts.is_empty() || !r.facts.iter().all(|f| matches!(f.role, Role::Detail | Role::WordDefinition)) {
            return r;
        }
        if let Some(d) = self.company(x, line) {
            return d;
        }
        let known = self.known(x, &r.facts);
        let before = (self.last.clone(), self.last_facts.clone(), self.defined.clone());
        // What this answer says is the dictionary again, not "earlier in the conversation": the
        // words of the links stand in its place.
        let own = self.topics.pop_back();
        self.topics.push_back(self.known(x, &[]).into_iter().collect());
        let defined = self.define_as(x, line, true, &known);
        self.topics.pop_back();
        self.topics.extend(own);
        match defined {
            Some(mut d) if d.tier != Tier::DontKnow && self.another_thing(x, line, &d.facts) && self.another_thing(x, line, &r.facts) => {
                self.one_sense(&mut d);
                d
            }
            Some(d) if d.tier != Tier::DontKnow && !self.another_thing(x, line, &d.facts) && self.fits(&d, x, line, &known) => {
                self.doubt = crate::Due::No;
                d
            }
            // Several words joined may be of several senses ("an arrangement and metaphysics").
            Some(mut d) if d.tier != Tier::DontKnow && r.facts.len() > 1 && !self.also_a_name(x, line) && !self.fits(&d, x, line, &known) => {
                self.one_sense(&mut d);
                d
            }
            _ => {
                (self.last, self.last_facts, self.defined) = before;
                r
            }
        }
    }

    /// The dictionary's definition of `x` when no fact says what it is.
    pub(crate) fn defined_with_links(&mut self, x: &str, line: &str) -> Option<Reply> {
        if let Some(d) = self.company(x, line) {
            return Some(d);
        }
        // Nothing says what x is, so every link about it may point at the sense.
        let said = self.links.iter().filter(|f| f.relation != Relation::RelatedTo && f.from.eq_ignore_ascii_case(x));
        let known: HashSet<String> = said.flat_map(|f| content_words(&f.to)).filter(|w| !x.starts_with(w.as_str())).collect();
        let mut d = self.define_as(x, line, true, &known)?;
        self.doubt = crate::Due::No;
        // Another sense may be meant: it is named as the one known, not passed off.
        if d.tier != Tier::DontKnow && (self.another_thing(x, line, &d.facts) || !self.fits(&d, x, line, &known)) {
            self.one_sense(&mut d);
        }
        Some(d)
    }

    /// Nothing known about somebody or something: said with its name and a next step.
    pub(crate) fn next_step(&self, reply: &mut Reply, line: &str) {
        if reply.tier != Tier::DontKnow || !reply.facts.is_empty() {
            return;
        }
        let asked = normalise(line);
        let after = |asks: &[&str]| asks.iter().find_map(|w| asked.strip_prefix(w));
        let what = matches!(&reply.intent, Intent::WhatIs(x) if reply.text == self.templates.say("unknown_what", &[("x", x)]));
        if !what && reply.text != self.templates.say("unknown", &[]) {
            return;
        }
        let rest = if what { after(&WHAT) } else { after(&WHO) };
        let name = |x: &str| if x.contains(' ') { as_typed(line, x).to_string() } else { self.named(line, x) };
        reply.text = match rest {
            // A blocked word is never said back.
            _ if self.net.find(line).is_some() => self.templates.say("unknown", &[]),
            // "What is my tax rate?": only the user can know.
            Some(x) if x.split(' ').any(|w| w == "my" || w == "our") => self.templates.say("unknown_yours", &[]),
            // "What is in my fridge?" asks about no thing that could be named back.
            Some(x) if x.split(' ').next().is_some_and(|w| NOT_NAMES.contains(&w)) => self.templates.say("unknown_that", &[]),
            Some(x) if x.split(' ').count() <= LONG => self.templates.say(if what { "unknown_what" } else { "unknown_who" }, &[("x", &name(x))]),
            Some(_) => self.templates.say("unknown_that", &[]),
            None if what => self.templates.say("unknown_that", &[]),
            None => return,
        };
    }

    /// Whether `text` says only that nothing is known, with no fact beside it.
    pub fn says_nothing_known(&self, text: &str) -> bool {
        let like = |name: &str| {
            let t = self.templates.say(name, &[("x", "\u{0}")]);
            let (start, end) = t.split_once('\u{0}').unwrap_or((&t, ""));
            text.starts_with(start) && text.ends_with(end)
        };
        ["unknown", "unknown_yours", "unknown_that"].iter().any(|n| text == self.templates.say(n, &[])) || like("unknown_what") || like("unknown_who")
    }
}

#[cfg(test)]
mod tests {
    use super::somebody;

    #[test]
    fn a_definition_of_somebody_is_known_by_its_first_words() {
        for d in ["a physician who specializes in the treatment of the mind", "a woman religious", "someone who controls a business", "(baseball) the person who plays second base", "the head of a church who is elected"] {
            assert!(somebody(d), "{d}");
        }
        for d in ["a tool for driving nails", "a building where patients receive treatment", "a set of chairs; used by someone"] {
            assert!(!somebody(d), "{d}");
        }
    }
}
