//! What the user tells about themselves: heard, with an offer to remember what it states.

use std::io;

use understand::lasting::lasting;
use understand::text::normalise;

use crate::parse::{parse, second_person};
use crate::personal::content_words;
use crate::turn::Pending;
use crate::{Answerer, Credit, Intent, Reply, Tier};

const ASKING: [&str; 21] = [
    "what", "where", "when", "why", "who", "how", "which", "is", "are", "was", "were", "do", "does", "did", "can", "could", "would", "should", "will", "tell", "explain",
];

pub(crate) fn is_question(line: &str) -> bool {
    line.trim_end().ends_with('?') || normalise(line).split(' ').next().is_some_and(|w| ASKING.contains(&w))
}

/// Sentences end at a stop followed by a space, so "me@example.com" stays whole.
fn sentences(line: &str) -> Vec<String> {
    let mut out = vec![String::new()];
    for w in line.split_whitespace() {
        let last = out.last_mut().expect("never empty");
        if !last.is_empty() {
            last.push(' ');
        }
        last.push_str(w.trim_end_matches(['.', '!', ';']));
        if w.ends_with(['.', '!', ';']) {
            out.push(String::new());
        }
    }
    out.retain(|s| !s.is_empty());
    out
}

/// The sentences of a line that state a lasting fact about the user.
pub(crate) fn statements(line: &str) -> Vec<String> {
    sentences(line).into_iter().filter(|s| !is_question(s) && lasting(s) && !content_words(s).is_empty() && !parse(s).subject.is_empty() && (!parse(s).relation.is_empty() || s.to_lowercase().starts_with(['i', 'w']))).collect()
}

impl Answerer {
    pub(crate) fn forget(&mut self, what: &str, intent: Intent) -> io::Result<Reply> {
        let hit = self.personal.best(what).filter(|h| h.1 >= self.cfg.recall).map(|h| h.0.id);
        self.last = Credit::NoFacts;
        let Some(id) = hit else { return Ok(self.plain("forget_none", &[], intent)) };
        let r = self.personal.delete(id, "forget")?;
        Ok(self.plain("forgotten", &[("fact", &second_person(&r.sentence))], intent))
    }

    /// The user told me something: heard, with an offer to remember what it states.
    pub(crate) fn told(&mut self, line: &str, sharing: bool) -> Reply {
        let facts = statements(line);
        let mut text = if sharing { self.templates.say("heard", &[]) } else { String::new() };
        if !facts.is_empty() {
            let said: Vec<String> = facts.iter().map(|f| second_person(f)).collect();
            let offer = self.templates.say("offer_remember", &[("fact", &said.join(", and that "))]);
            text = format!("{text} {offer}").trim().to_string();
            self.pending = Some(Pending::Remember(facts.clone()));
        }
        self.last = Credit::NoFacts;
        self.last_facts.clear();
        Reply { text, facts: Vec::new(), intent: Intent::Told(facts), tier: Tier::Plain }
    }

    pub(crate) fn remember_all(&mut self, facts: &[String]) -> io::Result<Reply> {
        // All of them or none.
        let _leave = maintenance::writing()?;
        let mut said = Vec::new();
        for f in facts {
            said.push(self.personal.remember(f)?);
        }
        self.last = Credit::Personal(self.personal.records.last().map(crate::Personal::origin).unwrap_or_default());
        Ok(self.plain("remembered", &[("fact", &said.join(", and that "))], Intent::Remember(facts.join(". "))))
    }
}
