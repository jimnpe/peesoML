//! What the user tells about themselves: heard, with an offer to remember what it states.

use std::io;

use understand::text::normalise;

use crate::parse::{VERBS, parse, second_person};
use crate::personal::content_words;
use crate::turn::Pending;
use crate::{Answerer, Credit, Intent, Reply, Tier};

/// What starts a sentence about the user.
const MINE: [&str; 6] = ["my", "our", "i", "we", "i've", "i'm"];
/// Verbs that make "I …" a fact worth offering to remember.
const I_DO: [&str; 28] = [
    "am", "was", "have", "had", "live", "lived", "work", "worked", "like", "love", "hate", "prefer", "own", "use", "drive", "play", "study", "studied", "bought", "moved", "started", "grew", "keep", "always", "never", "usually", "take", "speak",
];
/// Words of someone who needs something now.
const PASSING: [&str; 12] = ["problem", "problems", "trouble", "issue", "issues", "question", "questions", "help", "how", "what", "why", "something"];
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

/// "I am trying", "I'm having".
fn i_am_doing(w: &[String]) -> bool {
    let at = match w[0].as_str() {
        "i'm" | "we're" => 1,
        "i" | "we" if w.get(1).is_some_and(|v| v == "am" || v == "are") => 2,
        _ => return false,
    };
    w.get(at).is_some_and(|v| v.len() > 4 && v.ends_with("ing"))
}

/// The sentences of what the user told me that state something. `sharing`: they said they
/// wanted to tell me something, so it needn't be about themselves.
pub(crate) fn statements(line: &str, sharing: bool) -> Vec<String> {
    sentences(line)
        .into_iter()
        .filter(|s| {
            let w: Vec<String> = normalise(s).split(' ').map(|w| w.trim_matches(',').to_string()).collect();
            let mine = MINE.contains(&w[0].as_str());
            let i = matches!(w[0].as_str(), "i" | "we");
            let does = if i { w.get(1).is_some_and(|v| I_DO.contains(&v.as_str())) } else { w.iter().skip(1).any(|v| VERBS.contains(&v.as_str())) || w[0].starts_with("i'") };
            // "I'm installing it", "I have a problem": how things stand now, not a fact to keep.
            let passing = i_am_doing(&w) || w.iter().any(|x| PASSING.contains(&x.as_str()));
            w.len() >= 3 && !is_question(s) && (sharing || !passing) && does && (mine || sharing) && !content_words(s).is_empty() && !parse(s).subject.is_empty()
        })
        .collect()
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
        let facts = statements(line, sharing);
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
        let mut said = Vec::new();
        for f in facts {
            said.push(self.personal.remember(f)?);
        }
        self.last = Credit::Personal(self.personal.records.last().map(crate::Personal::origin).unwrap_or_default());
        Ok(self.plain("remembered", &[("fact", &said.join(", and that "))], Intent::Remember(facts.join(". "))))
    }
}
