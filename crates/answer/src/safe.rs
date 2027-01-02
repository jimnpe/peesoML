//! The output safety net in answering (see `fairness::safety`): every reply is checked before it
//! leaves the answerer.
//!
//! - Asked what a blocked word means ("what is X?", "what does X mean?", "is X offensive?"), the
//!   reply is how its dictionary labels it, without the word.
//! - A reply that would contain one says "I'd rather not repeat that word", followed by the rest
//!   of the answer when some of its facts are free of blocked words.
//! - Replies about the user's own memory still say what was done. The record keeps the user's
//!   words as they were; nothing the user types is filtered or stored here.

use std::io;

use fairness::safety::REFUSAL;

use crate::intent::{Intent, normalise, phrase};
use crate::{Answerer, Credit, Fact, Reply, Tier, render};

/// "what does X mean", "what is the meaning of X": the term asked about.
pub(crate) fn asked_meaning(line: &str) -> Option<String> {
    let t = normalise(line);
    let x = t
        .strip_prefix("what does ")
        .or_else(|| t.strip_prefix("what do "))
        .and_then(|r| r.strip_suffix(" mean"))
        .or_else(|| ["what is the meaning of ", "what is the definition of ", "meaning of "].iter().find_map(|p| t.strip_prefix(p)))?;
    Some(term(x))
}

/// Without "the word" and determiners.
fn term(x: &str) -> String {
    let x = phrase(x);
    ["word ", "term "].iter().find_map(|p| x.strip_prefix(p)).unwrap_or(&x).to_string()
}

impl Answerer {
    /// Answers a line; no reply contains a word the safety net blocks.
    pub fn answer(&mut self, line: &str) -> io::Result<Reply> {
        let typed = line;
        if let Some(r) = self.crisis_first(line)? {
            return Ok(r);
        }
        let tidy = &self.tidy(line);
        let line = tidy;
        self.nothing_taken();
        let mut reply = self.turn(line)?;
        self.say_withheld(&mut reply);
        let asked = match &reply.intent {
            Intent::WhatIs(x) | Intent::Slang(x) => Some(term(x)),
            Intent::Unknown(_) if !matches!(self.last, Credit::Personal(_)) => asked_meaning(line),
            _ => None,
        };
        if let Some(b) = asked.and_then(|x| self.net.find(&x).cloned()) {
            let text = self.templates.say("net_label", &[("refusal", REFUSAL), ("source", &b.source), ("labels", &b.labels)]);
            (self.last, self.doubt) = (Credit::Sources(vec![b.source]), crate::Due::No);
            self.last_facts.clear();
            return Ok(Reply { text, facts: Vec::new(), intent: reply.intent, tier: Tier::Plain });
        }
        let mut reply = if self.net.find(&reply.text).is_some() { self.without_the_word(reply) } else { reply };
        // Names of sources stay as they are.
        if matches!(reply.intent, Intent::Credit | Intent::Sources) {
            return Ok(reply);
        }
        self.finish(typed, &mut reply);
        self.help_again(&mut reply);
        Ok(reply)
    }

    /// The wording of a reply: the article the thing was asked about with, and names as names.
    pub(crate) fn finish(&self, typed: &str, reply: &mut Reply) {
        reply.text = crate::article::with_article(&reply.text, typed, render::subject(&reply.intent));
        reply.text = self.as_written(reply);
        reply.text = self.names_written(typed, reply);
    }

    fn without_the_word(&mut self, mut reply: Reply) -> Reply {
        let rest = match &reply.intent {
            Intent::Remember(_) => Some(self.templates.say("net_remembered", &[])),
            Intent::Told(_) => Some(self.templates.say("net_offer", &[])),
            Intent::Forget(_) => Some(self.templates.say("net_forgotten", &[])),
            Intent::Wrong(_) => Some(self.templates.say("net_flagged", &[])),
            _ if matches!(self.last, Credit::Personal(_)) => Some(self.templates.say("net_recall", &[])),
            // An inherited answer leans on its parent fact, and a slang answer on its label, so
            // neither is cut into parts.
            i if reply.tier == Tier::Plain && !matches!(i, Intent::Slang(_)) => self.clean_facts(&mut reply),
            _ => None,
        };
        let rest = rest.filter(|r| self.net.find(r).is_none());
        if rest.is_none() {
            reply.facts.clear();
            reply.tier = Tier::Plain;
            if !matches!(reply.intent, Intent::Credit) {
                self.last = Credit::NoFacts;
                self.last_facts.clear();
            }
        }
        reply.text = rest.map_or(REFUSAL.to_string(), |r| format!("{REFUSAL} {r}"));
        reply
    }

    /// The answer again from the facts that name no blocked word, or `None` when none is left.
    fn clean_facts(&mut self, reply: &mut Reply) -> Option<String> {
        let clean = |f: &Fact| self.net.find(&f.from).is_none() && self.net.find(&f.to).is_none() && f.text.as_ref().is_none_or(|t| self.net.find(t).is_none());
        let kept: Vec<Fact> = reply.facts.iter().filter(|f| clean(f)).cloned().collect();
        if kept.is_empty() {
            return None;
        }
        let text = render::compose(&self.templates, &reply.intent, &kept, crate::hedged(&kept, &self.cfg));
        self.net.find(&text).is_none().then(|| {
            self.last = Credit::Sources(render::credits(&kept));
            self.last_facts = kept.clone();
            // What the other side says is no longer in it.
            self.doubt = if crate::hedge::unsure(&reply.intent, &kept, &self.cfg) { crate::Due::Needed } else { crate::Due::No };
            reply.facts = kept;
            text
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_term_asked_about() {
        assert_eq!(asked_meaning("What does the word zorb mean?").as_deref(), Some("zorb"));
        assert_eq!(asked_meaning("what's the meaning of zorb").as_deref(), Some("zorb"));
        assert_eq!(asked_meaning("what do zorbs mean").as_deref(), Some("zorbs"));
        assert_eq!(asked_meaning("where do zorbs live"), None);
    }
}
