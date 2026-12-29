//! What a word means, from the dictionaries (see the `dictionary` crate): asked for outright
//! ("what does X mean?"), or when "what is X?" has no answer from facts. The definition is quoted
//! as the dictionary has it and credited to it; the first dictionary with the word is used.

use std::collections::HashSet;
use std::io;
use std::path::PathBuf;

use fairness::labels::Label;
use fairness::wording::{Note, people};
use dictionary::{Dictionary, NAME, Sense, shorten};
use storage_mmap::Relation;
use understand::question::{Kind, Question};

use crate::fact::Fact;
use crate::intent::{Intent, normalise};
use crate::safe::asked_meaning;
use crate::sense_pool::content_words;
use crate::{Answerer, Credit, Reply, Tier};

mod order;
mod short;
use short::stands_for;
pub(crate) use order::Around;
use order::{Context, order};

/// Most further senses said at once, when asked for them.
const MORE: usize = 3;
pub fn open(paths: &[PathBuf]) -> io::Result<Vec<Dictionary>> {
    paths.iter().map(|p| Dictionary::open(p)).collect()
}

/// Ways to ask for a word's other senses: before and after the word, or with "it" for the last one.
const OTHERS: [(&str, &str); 13] = [
    ("what else does ", " mean"), ("what else can ", " mean"), ("what else could ", " mean"), ("what other meanings does ", " have"), ("what other meaning does ", " have"),
    ("does ", " have other meanings"), ("does ", " have another meaning"), ("does ", " have any other meanings"), ("does ", " mean anything else"), ("can ", " mean anything else"),
    ("what are the other meanings of ", ""), ("what are all the meanings of ", ""), ("other meanings of ", ""),
];
const OTHERS_OF_IT: [&str; 7] = ["other meanings", "any other meanings", "any other meaning", "what are the other meanings", "are there other meanings", "are there any other meanings", "anything else it can mean"];

/// "What else does X mean?": X, or "it" for the word just defined.
fn others_asked(line: &str) -> Option<String> {
    let t = normalise(line);
    if OTHERS_OF_IT.contains(&t.as_str()) {
        return Some("it".into());
    }
    let x = OTHERS.iter().find_map(|(before, after)| t.strip_prefix(before)?.strip_suffix(after))?;
    Some(if x == "it" || x == "that" { "it".into() } else { crate::intent::phrase(x) }).filter(|x| !x.is_empty())
}

/// `word` with the capitals the user gave it ("ASEAN"), when it is in the line.
fn as_typed<'a>(line: &'a str, word: &'a str) -> &'a str {
    let same = |i: &usize| line.get(*i..i + word.len()).is_some_and(|w| w.eq_ignore_ascii_case(word));
    let starts = line.char_indices().map(|(i, _)| i).filter(|&i| line[..i].chars().next_back().is_none_or(|c| !c.is_alphanumeric()));
    starts.into_iter().find(same).map_or(word, |i| &line[i..i + word.len()])
}

/// Asked for as "a wug".
fn as_one(x: &str, line: &str) -> bool {
    let t = normalise(line);
    [" a ", " an "].iter().any(|a| t.contains(&format!("{a}{x}")))
}

/// At least two of the word's senses, and half of those with a usage label, are offensive or slurs.
fn often_offensive(c: &fairness::Check, word: &str) -> bool {
    let senses = c.usage.of(word);
    let bad = senses.iter().filter(|s| s.labels.has(Label::Offensive) || s.labels.has(Label::Slur)).count();
    bad >= 2 && 2 * bad >= senses.len()
}

impl Answerer {
    /// "What does X mean?": answered before any fact is looked up.
    pub(crate) fn meaning_asked(&mut self, line: &str) -> Option<Reply> {
        let x = asked_meaning(line).or_else(|| normalise(line).strip_prefix("define ").map(crate::intent::phrase))?;
        self.define(&x, line, false)
    }

    /// "What is X?" answered from ConceptNet alone: a definition says it better than a list of
    /// what X is a kind of. Packs, Wikidata and pages read online know the user's own field, so
    /// their answers stay.
    pub(crate) fn better_defined(&mut self, r: Reply, line: &str) -> Reply {
        let Intent::WhatIs(x) = &r.intent else { return r };
        let general = !r.facts.is_empty() && r.facts.iter().flat_map(|f| &f.credits).all(|c| c.starts_with("ConceptNet"));
        if !general {
            return r;
        }
        let vague = r.facts.iter().all(|f| f.relation == Relation::RelatedTo);
        let known: HashSet<String> = if vague { HashSet::new() } else { r.facts.iter().flat_map(|f| content_words(&f.to)).filter(|w| !x.starts_with(w.as_str())).collect() };
        let said = as_typed(line, x).to_string();
        // The facts are about the sense people mean more often than not, so the definition must
        // share a word with them, unless the dictionary is sure by itself: it has the word as it
        // was written (not "ford" for "Ford", or "future" for "futures"), with one sense or with
        // uses counted. A name whose own sense it lacks ("Indiana", then only a pop artist)
        // stays with the facts.
        let (a_name, senses) = (self.also_a_name(x, line), self.dictionary_senses(x).map_or(Vec::new(), |s| s.0));
        let sure = senses.iter().filter(|s| s.pos == "noun").count() < 2 || senses.iter().any(|s| s.uses > 0);
        let fits = |d: &Reply| {
            let word = &d.facts[0].from;
            let same = *word == said || !said.contains(char::is_uppercase) && word.eq_ignore_ascii_case(x);
            vague || !a_name && (same && sure || content_words(&d.facts[0].to).iter().any(|w| known.contains(w)))
        };
        let before = (self.last.clone(), self.last_facts.clone(), self.defined.clone());
        match self.define_as(x, line, true, &known) {
            Some(d) if fits(&d) => {
                self.doubt = crate::Due::No;
                d
            }
            _ => {
                (self.last, self.last_facts, self.defined) = before;
                r
            }
        }
    }

    /// The first dictionary's senses of `x` that may be said, and its credit.
    pub(super) fn dictionary_senses(&self, x: &str) -> Option<(Vec<Sense>, String)> {
        let k = &self.knowledge;
        let judged = |s: &Sense| k.fairness.as_ref().map(|c| (c.assess(&s.word.to_lowercase(), Relation::IsA, &s.definition, true), c.usage.of(&s.word.to_lowercase()).iter().any(|u| u.all && u.labels.hidden())));
        // Labelled senses are not in the file. A word another dictionary knows in labelled senses
        // only stays out too, and so does what the user or a reviewer flagged.
        let shown = |s: &Sense| judged(s).is_none_or(|(a, only_labelled)| a.released || a.quarantine.is_none() && !only_labelled);
        k.dictionaries.iter().find_map(|d| {
            let senses: Vec<Sense> = d.all(x).into_iter().filter(|s| s.pos != NAME && shown(s)).collect();
            (!senses.is_empty()).then(|| (senses, d.credit.clone()))
        })
    }

    /// The same with the sense to say first in front; `known`: words of what the facts say it is.
    fn meanings(&self, x: &str, line: &str, thing: bool, known: &HashSet<String>) -> Option<(Vec<Sense>, String)> {
        if let Some(found) = self.written_so(x, line) {
            return Some(found);
        }
        let (mut senses, credit) = self.dictionary_senses(x)?;
        if self.fitting(x, line, &mut senses) {
            return Some((senses, credit));
        }
        if senses.is_empty() {
            return None;
        }
        // Written the way the dictionary writes one of its senses ("PIN"): that one is meant.
        let said = as_typed(line, x);
        if said.contains(char::is_uppercase) && senses.iter().any(|s| s.word == said) {
            senses.sort_by_key(|s| s.word != said);
            let n = senses.iter().filter(|s| s.word == said).count();
            let rest = senses.split_off(n);
            let mut first = self.ordered(x, line, thing, senses, known);
            first.extend(rest);
            return Some((first, credit));
        }
        Some((self.ordered(x, line, thing, senses, known), credit))
    }

    /// The dictionary knows that `x` is a name too, but not whose; "a turkey" is no name.
    pub(crate) fn also_a_name(&self, x: &str, line: &str) -> bool {
        !as_one(x, line) && self.knowledge.dictionaries.iter().any(|d| d.exact(x).iter().any(|s| s.pos == NAME))
    }

    fn ordered(&self, x: &str, line: &str, thing: bool, senses: Vec<Sense>, known: &HashSet<String>) -> Vec<Sense> {
        let own: HashSet<String> = content_words(x).into_iter().collect();
        let not_own = |w: &String| !own.contains(w);
        let context = Context { asked: content_words(line).into_iter().filter(not_own).collect(), recent: self.topics.iter().flatten().filter(|w| not_own(w)).cloned().collect(), known: known.clone() };
        order(senses, thing, as_one(x, line), &context, || self.knowledge.around(x))
    }

    /// The definition as it may be said, and what to say about its wording (see
    /// `fairness::wording`); `None` when the check holds it back.
    pub(super) fn worded(&self, s: &Sense) -> Option<(String, Vec<String>)> {
        let say = |name: &str, vars: &[(&str, &str)]| self.templates.say(name, vars);
        let Some(c) = &self.knowledge.fairness else { return Some((s.definition.clone(), Vec::new())) };
        let checked = c.wording.check(&c.groups, &s.word.to_lowercase(), &s.definition)?;
        let labels = c.usage.tag(&s.word.to_lowercase(), &s.definition, true).map(|t| t.labels).filter(|l| people(&c.groups, &s.word.to_lowercase(), &s.definition) && (l.hidden() || l.has(Label::Dated)));
        let mut wording = checked.notes;
        let own = c.wording.of_word(&s.word).filter(|_| people(&c.groups, &s.word.to_lowercase(), &s.definition));
        // The word itself is named once, with its labels if it has any.
        wording.retain(|n| Some(n) != own.as_ref() && !matches!((n, &own), (Note::Dated(a, _), Some(Note::Dated(b, _))) if a.eq_ignore_ascii_case(b)));
        let labels = labels.map(|l| l.iter().map(Label::name).collect::<Vec<_>>().join(" and "));
        let mut notes: Vec<String> = match (labels, own) {
            (Some(l), Some(Note::Dated(_, Some(y)))) => vec![say("means_marked_today", &[("labels", &l), ("y", &y)])],
            (Some(l), _) => vec![say("means_marked", &[("labels", &l)])],
            (None, Some(own)) => {
                wording.insert(0, own);
                Vec::new()
            }
            (None, None) => Vec::new(),
        };
        notes.extend(wording.iter().map(|n| match n {
            Note::Dated(x, Some(y)) => say("means_dated", &[("x", x), ("y", y)]),
            Note::Dated(x, None) => say("means_dated_only", &[("x", x)]),
            Note::Race(x) => say("means_race", &[("x", x)]),
        }));
        notes.extend(checked.cut.then(|| say("means_cut", &[])));
        Some((checked.definition, notes))
    }

    /// What the dictionary says about `x`: its first sense only; `None` when none has it, or only
    /// with senses the fairness check or the safety net holds back.
    pub(crate) fn define(&mut self, x: &str, line: &str, thing: bool) -> Option<Reply> {
        self.define_as(x, line, thing, &HashSet::new())
    }

    fn define_as(&mut self, x: &str, line: &str, thing: bool, known: &HashSet<String>) -> Option<Reply> {
        if self.net.find(x).is_some() {
            return None;
        }
        let (senses, credit) = self.meanings(x, line, thing, known)?;
        let short = senses.iter().filter(|s| s.is_short()).count();
        let (s, (definition, mut notes)) = senses.into_iter().find_map(|s| self.worded(&s).map(|w| (s, w)))?;
        if notes.is_empty() && self.knowledge.fairness.as_ref().is_some_and(|c| often_offensive(c, &s.word.to_lowercase()) && !people(&c.groups, &s.word.to_lowercase(), &s.definition)) {
            notes.push(self.templates.say("means_offensive", &[]));
        }
        self.defined = (s.word.to_lowercase(), vec![s.definition.clone()]);
        let text = match stands_for(&definition).filter(|_| s.is_short()) {
            Some(rest) => {
                if short > 1 {
                    notes.insert(0, self.templates.say("means_more", &[]));
                }
                let long = self.spelled_out(rest);
                self.templates.say("means_stands", &[("x", &self.named(line, &s.word)), ("y", shorten(&long))])
            }
            None => self.templates.say("means", &[("x", &self.named(line, &s.word)), ("y", shorten(&definition))]),
        };
        Some(self.defined_reply(std::iter::once(text).chain(notes).collect::<Vec<_>>().join(" "), &[s], &credit, x))
    }

    /// "What else does it mean?": the next senses, each once.
    pub(crate) fn others_asked(&mut self, line: &str) -> Option<Reply> {
        let asked = others_asked(line)?;
        let last = self.last_facts.first().is_some_and(|f| f.from.to_lowercase() == self.defined.0);
        let x = if asked == "it" { last.then(|| self.defined.0.clone())? } else { asked };
        if self.net.find(&x).is_some() {
            return None;
        }
        let (senses, credit) = self.meanings(&x, "", false, &HashSet::new())?;
        let said_as = senses[0].word.clone();
        let word = said_as.to_lowercase();
        if self.defined.0 != word {
            self.defined = (word.clone(), vec![senses[0].definition.clone()]);
        }
        let free = |s: &Sense| self.knowledge.fairness.as_ref().is_none_or(|c| !c.assess(&s.word.to_lowercase(), Relation::IsA, &s.definition, true).hidden());
        let new = senses.into_iter().filter(|s| !self.defined.1.contains(&s.definition) && free(s));
        let next: Vec<(Sense, (String, Vec<String>))> = new.filter_map(|s| self.worded(&s).map(|w| (s, w))).take(MORE).collect();
        if next.is_empty() {
            let name = if self.defined.1.len() > 1 { "means_no_more" } else { "means_only" };
            return Some(Reply { text: self.templates.say(name, &[("x", &self.named(line, &said_as))]), facts: Vec::new(), intent: Intent::Worked, tier: Tier::Plain });
        }
        self.defined.1.extend(next.iter().map(|(s, _)| s.definition.clone()));
        let said: Vec<&str> = next.iter().map(|(s, (d, _))| shorten(stands_for(d).filter(|_| s.is_short()).unwrap_or(d))).collect();
        let mut notes: Vec<String> = next.iter().flat_map(|(_, (_, n))| n.clone()).collect();
        notes.dedup();
        let text = self.templates.say("means_also", &[("x", &self.named(line, &said_as)), ("y", &said.join(". Or: "))]);
        let senses: Vec<Sense> = next.into_iter().map(|(s, _)| s).collect();
        Some(self.defined_reply(std::iter::once(text).chain(notes).collect::<Vec<_>>().join(" "), &senses, &credit, &x))
    }

    fn defined_reply(&mut self, text: String, senses: &[Sense], credit: &str, x: &str) -> Reply {
        let fact = |s: &Sense| Fact {
            from: s.word.clone(), relation: Relation::IsA, to: s.definition.clone(), incoming: false, weight: 1.0, sources: 1, credits: vec![credit.to_string()],
            text: Some(text.clone()), matched: 1.0, sense: 0, ids: (0, 0),
        };
        let facts: Vec<Fact> = senses.iter().map(fact).collect();
        self.last = Credit::Sources(vec![credit.to_string()]);
        self.last_facts = facts.clone();
        // Quoted, so never rephrased; still the question a follow-up leans on.
        self.history.push(Question::new(Kind::What, x, ""));
        Reply { text, facts, intent: Intent::Worked, tier: Tier::Plain }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn other_senses_when_asked() {
        assert_eq!(others_asked("What else does wug mean?").as_deref(), Some("wug"));
        assert_eq!(others_asked("what else can it mean?").as_deref(), Some("it"));
        assert_eq!(others_asked("Any other meanings?").as_deref(), Some("it"));
        assert_eq!(others_asked("what does wug mean?"), None);
    }

    #[test]
    fn keeps_the_users_capitals() {
        assert_eq!(as_typed("What is a snowWug, or the WUG?", "wug"), "WUG");
        assert_eq!(as_typed("Was sind Wügs?", "zorb"), "zorb");
    }
}
