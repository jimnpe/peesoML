//! Follow-up memory: the last five questions, newest first, so a short follow-up can lean on
//! them. "It", "they" and "that" stand for the last thing asked about; "what about X?" and "and
//! X?" repeat the last question for X; "and where?" asks another question about the same thing.

use std::collections::VecDeque;

use crate::question::{self, Kind, Question};
use crate::shape::{fit, strip_end, strip_start};
use crate::text::words;

/// Questions remembered.
pub const TURNS: usize = 5;

const POINTERS: [&str; 9] = ["it", "they", "them", "that", "this", "those", "these", "one", "ones"];
const OPENERS: [&str; 13] = ["and", "so", "ok", "okay", "but", "then", "well", "hey", "oh", "um", "uh", "also", "now"];
const CLOSERS: [&str; 6] = ["then", "though", "please", "exactly", "instead", "too"];
/// The same question about something else.
const SWAP: [&str; 5] = ["what|how about {x}", "how bout {x}", "[and] of|for|with {x}", "same|likewise [question] for|with|about {x}", "or {x}"];
/// Another question about the same thing, said with its question word alone.
const SHORT: [(Kind, &str); 8] = [
    (Kind::UsedFor, "what do|does they|it|that|those|these do"),
    (Kind::Where, "where [is|are|to] [it|they|that]"),
    (Kind::UsedFor, "what for"),
    (Kind::UsedFor, "used for what"),
    (Kind::Opposite, "[what] [is] the|its opposite [of] [it|that]"),
    (Kind::Effects, "what does|do it|that|they|this cause"),
    (Kind::Causes, "what [can|could|might] cause|causes it|that|this|them"),
    (Kind::Causes, "caused by what"),
];

/// What a follow-up turned out to mean.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Resolved {
    /// The full question it stands for.
    Full(Question),
    /// It points at something nobody mentioned: ask what is meant by this word.
    Unclear(String),
}

#[derive(Clone, Debug, Default)]
pub struct History {
    turns: VecDeque<Question>,
}

fn pointer(x: &str) -> bool {
    POINTERS.contains(&x)
}

impl History {
    /// Keeps a question (its concept, never the reply); the oldest of more than five is dropped.
    pub fn push(&mut self, q: Question) {
        self.turns.push_front(q);
        self.turns.truncate(TURNS);
    }

    pub fn clear(&mut self) {
        self.turns.clear();
    }

    pub fn last(&self) -> Option<&Question> {
        self.turns.front()
    }

    /// Whether `line` is another question about the same thing ("what do they do").
    pub fn asks_more(line: &str) -> bool {
        let w = words(line);
        SHORT.iter().any(|(_, s)| fit(s, &w).is_some())
    }

    /// What `line` means as a follow-up, or `None` when it stands on its own.
    pub fn resolve(&self, line: &str) -> Option<Resolved> {
        // "IT" in capitals is the field, not the pronoun.
        if line.split(|c: char| !c.is_alphanumeric()).any(|w| w == "IT") && line.chars().any(char::is_lowercase) {
            return None;
        }
        let mut w = words(line);
        let joined = w.first().is_some_and(|f| f == "and" || f == "or");
        strip_start(&mut w, &OPENERS);
        strip_end(&mut w, &CLOSERS);
        if w.is_empty() || w.len() > 14 {
            return None;
        }
        let last = self.last();
        if ["why", "why is that", "why is it", "why so", "how come", "why are they"].contains(&w.join(" ").as_str()) {
            // Only a claim has a why: "is ice cold?" "why?" asks why ice is cold.
            let claim = last.filter(|q| q.kind == Kind::Property)?;
            return Some(Resolved::Full(Question { kind: Kind::Why, x: format!("{} {}", claim.x, claim.y), y: String::new() }));
        }
        for (kind, shape) in SHORT {
            if fit(shape, &w).is_some() {
                let word = w.iter().find(|x| pointer(x)).unwrap_or(&w[0]).clone();
                return Some(last.map_or(Resolved::Unclear(word), |q| Resolved::Full(Question::new(kind, &q.x, ""))));
            }
        }
        let swap = SWAP.iter().find_map(|s| fit(s, &w)).or_else(|| if joined { fit("[a|an|the] {x}", &w) } else { None });
        if let Some(s) = swap {
            let x = s.x.join(" ");
            let own = s.x.iter().any(|w| ["my", "our", "your"].contains(&w.as_str()));
            return match last {
                _ if pointer(&x) => Some(Resolved::Unclear(x)),
                Some(q) if !own && matches!(q.kind, Kind::Common) => Some(Resolved::Full(Question::new(Kind::Common, &q.x, &x))),
                // "The colour of a lemon", "what about a lime?": only the end is another one.
                Some(q) if !own && q.kind != Kind::Why => match q.x.rfind(" of ") {
                    Some(i) => Some(Resolved::Full(Question::new(q.kind, &format!("{} of {x}", &q.x[..i]), &q.y))),
                    // A longer stretch is more than the name of a thing, so what to change in it isn't known.
                    None if q.x.split(' ').count() > 3 => None,
                    None => Some(Resolved::Full(Question::new(q.kind, &x, &q.y))),
                },
                _ => None,
            };
        }
        let mut q = question::read(line)?;
        if !pointer(&q.x) && !pointer(&q.y) {
            return None;
        }
        // "is that true?" is about the last answer, not about a thing.
        if q.kind == Kind::Property && ["true", "right", "correct", "so", "all", "it", "that"].contains(&q.y.as_str()) {
            return None;
        }
        let word = if pointer(&q.x) { q.x.clone() } else { q.y.clone() };
        let Some(last) = last else { return Some(Resolved::Unclear(word)) };
        if pointer(&q.x) {
            q.x = last.x.clone();
        }
        if pointer(&q.y) {
            q.y = last.x.clone();
        }
        Some(Resolved::Full(q))
    }

    /// The question `line` completes after "what do you mean by it?": a bare name.
    pub fn complete(kind: Kind, line: &str) -> Option<Question> {
        let mut w = words(line);
        strip_start(&mut w, &["i mean", "i meant", "the", "a", "an", "about", "well", "oh", "sorry"]);
        let s = fit("{x}", &w).filter(|s| s.x.len() <= 3 && !s.x.iter().any(|x| pointer(x) || ["my", "our", "your", "never", "nothing", "no", "yes"].contains(&x.as_str())))?;
        Some(Question::new(kind, &s.x.join(" "), ""))
    }
}
