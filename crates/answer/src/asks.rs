//! Lines that need asking back or an honest "I can't": a question that points at something
//! nobody named, and a request to do something in the world. Also the small talk around the
//! part of a line that matters.

use understand::pointing::{self, Missing};
use understand::request::{self, Request, sentences};
use understand::text::words;
use understand::{Act, talk};

use crate::turn::Pending;
use crate::{Answerer, Credit, Intent, Reply, Tier};

/// "Yes, that's good, what's the cost?" from where its small talk ends.
fn after_talk(sentence: &str) -> &str {
    let mut rest = sentence;
    while let Some((first, more)) = rest.split_once(", ").or_else(|| rest.split_once(" - ")) {
        let more = more.trim_start();
        if talk::read(first).is_none_or(|a| matches!(a, Act::BadMood | Act::Opening)) || words(more).len() < 2 {
            break;
        }
        rest = ["but ", "and ", "so "].iter().find_map(|p| more.strip_prefix(p)).unwrap_or(more);
    }
    rest
}

/// What stays of a line without the small talk around it ("Thanks. What's a lamp? Bye!"), and
/// the thanks or goodbye that was in it. `None` when nothing or everything of it is small talk.
pub(crate) fn core(line: &str) -> Option<(String, Option<Act>)> {
    let parts: Vec<(String, bool)> = sentences(line).into_iter().map(|(s, q)| (after_talk(&s).to_string(), q)).collect();
    let cut = parts.iter().map(|p| p.0.len()).sum::<usize>() < sentences(line).iter().map(|p| p.0.len()).sum();
    let acts: Vec<Option<Act>> = parts.iter().map(|(s, q)| talk::read(&if *q { format!("{s}?") } else { s.clone() })).collect();
    let light = |a: &Option<Act>| a.is_some_and(|a| !matches!(a, Act::Opening | Act::BadMood | Act::WhoAreYou | Act::CanDo));
    let from = acts.iter().take_while(|a| light(a)).count();
    let to = acts.len() - acts[from..].iter().rev().take_while(|a| light(a)).count();
    if from >= to || ((from, to) == (0, parts.len()) && !cut) {
        return None;
    }
    let ending = |(s, q): &(String, bool)| format!("{s}{}", if *q { "?" } else { "." });
    let polite = acts.iter().flatten().copied().find(|a| matches!(a, Act::Thanks | Act::Bye | Act::Done));
    let kept = &parts[from..to];
    let text = if kept.len() == 1 && !kept[0].1 { kept[0].0.clone() } else { kept.iter().map(ending).collect::<Vec<_>>().join(" ") };
    Some((text, polite))
}

impl Answerer {
    /// Asks which one is meant, when a question points at something this chat never named.
    pub(crate) fn lacking(&mut self, line: &str, recorded: bool) -> Option<Reply> {
        let missing = pointing::read(line)?;
        let named = recorded || self.history.last().is_some();
        let (name, x) = match &missing {
            // "Book a table at that restaurant": it can't, whichever it is.
            Missing::Which(_) if request::read(line).is_some() => return None,
            // What it points at was named: the follow-up rules see to it.
            Missing::Pointer(_) | Missing::Other if named => return None,
            Missing::Pointer(w) => ("which", w.clone()),
            Missing::Whole(w) => ("which_of", w.clone()),
            Missing::Which(w) => ("which_thing", w.clone()),
            Missing::Other => ("which_else", String::new()),
        };
        // "What's the wifi password?" may be something the user told.
        if let Some(r) = self.recall(line, Intent::Unknown(understand::text::normalise(line))) {
            return Some(r);
        }
        let text = self.templates.say(name, &[("x", &x)]);
        let short = sentences(line).len() == 1;
        self.pending = match missing {
            Missing::Pointer(w) if short => Some(Pending::Named(line.to_string(), w)),
            Missing::Whole(w) => Some(Pending::Named(format!("what is the {w} of it"), "it".into())),
            _ => None,
        };
        (self.last, self.last_facts) = (Credit::NoFacts, Vec::new());
        Some(Reply { text, facts: Vec::new(), intent: Intent::Unclear(x), tier: Tier::Asked })
    }

    /// "I can't do that yet", for a clear request to do something.
    pub(crate) fn cannot(&mut self, line: &str) -> Option<Reply> {
        let asked = request::read(line)?;
        (self.last, self.last_facts) = (Credit::NoFacts, Vec::new());
        Some(match asked {
            Request::Keep => self.plain("cant_keep", &[], Intent::Cannot),
            Request::Deed => self.chat("cant", Intent::Cannot, Tier::Plain),
        })
    }
}

/// The question with the thing named after "what do you mean by it?" put in: "how much does it
/// cost" and "a lamp" make "how much does a lamp cost".
pub(crate) fn filled(question: &str, word: &str, name: &str) -> Option<String> {
    let name = name.trim().trim_end_matches(['.', '!', '?']);
    let name = ["i mean ", "I mean ", "the one in ", "of "].iter().find_map(|p| name.strip_prefix(p)).unwrap_or(name);
    if words(name).len() > 5 || crate::told::is_question(name) || ["no", "yes", "never", "nothing"].contains(&words(name).first()?.as_str()) {
        return None;
    }
    let w = words(question);
    let at = w.iter().position(|x| x == word)?;
    // "Her birthday", but "who taught her".
    let hers = word == "her" && w.get(at + 1).is_some_and(|n| !["in", "at", "to", "on", "with", "for", "by", "and", "then", "as", "from", "about", "a", "the"].contains(&n.as_str()));
    let own = hers || matches!(word, "its" | "their" | "his" | "theirs" | "hers");
    let put = if own { format!("{name}'s") } else { name.to_string() };
    Some(w.iter().enumerate().map(|(i, x)| if i == at { put.as_str() } else { x.as_str() }).collect::<Vec<_>>().join(" "))
}
