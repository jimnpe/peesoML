//! One turn of the conversation, cheapest step first; each step runs only when the one before
//! it had no answer:
//!
//! 1. an answer to what I just asked or offered ("yes", or the name of the thing meant)
//! 2. small talk, and follow-ups that lean on the last questions (a few string checks)
//! 3. the exact rules (`answer_unchecked`)
//! 4. other wordings of the same questions, asked again in the plain wording
//! 5. something the user tells about themselves: an offer to remember it
//!
//! See the `understand` crate for the rules.

use std::io;

use understand::question::{self, Kind, Question};
use understand::text::normalise;
use understand::{Act, History, Resolved, talk};

use crate::parse::{VERBS, parse, second_person};
use crate::personal::content_words;
use crate::{Answerer, Credit, Intent, Personal, Reply, Tier, classify};

/// What the next message may answer. It lasts one turn.
#[derive(Clone, Debug, PartialEq)]
pub enum Pending {
    /// "Go ahead": the next message is what the user wanted to share.
    Share,
    /// "Want me to remember that …?"
    Remember(Vec<String>),
    /// "What do you mean by it?": the question waiting for its concept.
    Which(Kind),
}

/// Words that name no concept of their own: the plain rules would look up the word itself.
const NO_CONCEPT: [&str; 18] =
    ["what", "it", "they", "them", "that", "those", "these", "you", "he", "she", "him", "her", "who", "me", "us", "we", "i", "this"];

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

/// The question behind an intent, when it is one follow-ups can lean on.
pub fn question_of(intent: &Intent) -> Option<Question> {
    let one = |k, x: &str| Some(Question::new(k, x, ""));
    match intent {
        Intent::WhatIs(x) => one(Kind::What, x),
        Intent::UsedFor(x) => one(Kind::UsedFor, x),
        Intent::Where(x) => one(Kind::Where, x),
        Intent::Effects(x) => one(Kind::Effects, x),
        Intent::CausesOf(x) => one(Kind::Causes, x),
        Intent::Opposite(x) => one(Kind::Opposite, x),
        Intent::WhatIf(x) => one(Kind::WhatIf, x),
        Intent::Why(x) => one(Kind::Why, x),
        Intent::IsProperty(x, y) => Some(Question::new(Kind::Property, x, y)),
        Intent::CommonGround(x, y) => Some(Question::new(Kind::Common, x, y)),
        _ => None,
    }
}

fn is_question(line: &str) -> bool {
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
fn statements(line: &str, sharing: bool) -> Vec<String> {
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
    /// The remembered record that answers `line`, if it names enough of its subject.
    pub(crate) fn recall(&mut self, line: &str, intent: Intent) -> Option<Reply> {
        let (r, score) = self.personal.best(line)?;
        if score < self.cfg.recall {
            return None;
        }
        self.last = Credit::Personal(Personal::origin(r));
        let fact = second_person(&r.sentence);
        // "next Tuesday" is counted from the day it was said.
        let day = understand::calendar::Date::parse(&r.date).and_then(|said| Some((said, understand::when::meant_day(&r.sentence, said)?)));
        Some(match day {
            Some((said, day)) => self.plain("recall_day", &[("fact", &fact), ("said", &said.long()), ("day", &day.long())], intent),
            None => self.plain("recall", &[("fact", &fact)], intent),
        })
    }

    pub(crate) fn turn(&mut self, line: &str) -> io::Result<Reply> {
        let reply = self.steps(line)?;
        let asked = match &reply.intent {
            Intent::Remember(s) => Some(Question::new(Kind::What, &parse(s).subject, "")).filter(|q| !q.x.is_empty()),
            i => question_of(i),
        };
        if let Some(q) = asked {
            self.history.push(q);
        }
        Ok(reply)
    }

    fn steps(&mut self, line: &str) -> io::Result<Reply> {
        let exact = classify(line);
        // Commands about memory, credit and flags are never small talk or follow-ups.
        let command = matches!(exact, Intent::Remember(_) | Intent::Forget(_) | Intent::Credit | Intent::Wrong(_) | Intent::Slang(_));
        let mut line = line.to_string();
        match self.pending.take() {
            Some(Pending::Remember(facts)) if !command => match talk::yes_no(&line) {
                Some(true) => return self.remember_all(&facts),
                Some(false) => return Ok(self.say("declined", Intent::Declined)),
                None => {}
            },
            Some(Pending::Which(kind)) if !command && exact_is_open(&exact) && talk::read(&line).is_none() => {
                if let Some(q) = History::complete(kind, &line) {
                    line = q.plain();
                }
            }
            Some(Pending::Share) if !command && !is_question(&line) && talk::read(&line).is_none() => return Ok(self.told(&line, true)),
            _ => {}
        }
        if command {
            return self.answer_unchecked(&line);
        }
        if let Some(act) = talk::read(&line).filter(|_| exact != Intent::Frustration) {
            return Ok(self.small_talk(act));
        }
        match self.history.resolve(&line) {
            // "Why?" after "I don't know" asks about that, not about the claim.
            Some(Resolved::Full(q)) if q.kind == Kind::Why && !matches!(self.last, Credit::Sources(_)) => {
                return Ok(self.dont_know(Intent::Unknown(normalise(&line))));
            }
            Some(Resolved::Full(q)) => line = q.plain(),
            Some(Resolved::Unclear(word)) => {
                self.pending = question::read(&line).filter(|q| q.y.is_empty()).map(|q| Pending::Which(q.kind));
                let text = self.templates.say("which", &[("x", &word)]);
                self.last = Credit::NoFacts;
                self.last_facts.clear();
                return Ok(Reply { text, facts: Vec::new(), intent: Intent::Unclear(word), tier: Tier::Asked });
            }
            None => {}
        }
        let empty = question_of(&classify(&line)).is_some_and(|q| NO_CONCEPT.contains(&q.x.as_str()));
        let first = if empty { None } else { Some(self.answer_unchecked(&line)?) };
        if let Some(r) = first.as_ref().filter(|r| r.tier != Tier::DontKnow) {
            return Ok(r.clone());
        }
        if let Some(q) = question::read(&line).filter(|q| !NO_CONCEPT.contains(&q.x.as_str())) {
            let plain = q.plain();
            if normalise(&plain) != normalise(&line) {
                return self.answer_unchecked(&plain);
            }
        }
        if !statements(&line, false).is_empty() && !is_question(&line) {
            return Ok(self.told(&line, false));
        }
        Ok(first.unwrap_or_else(|| self.dont_know(Intent::Unknown(normalise(&line)))))
    }

    fn say(&mut self, name: &str, intent: Intent) -> Reply {
        self.last = Credit::NoFacts;
        self.last_facts.clear();
        self.plain(name, &[], intent)
    }

    fn small_talk(&mut self, act: Act) -> Reply {
        let name = match act {
            Act::Greeting => return self.say("greeting", Intent::Greeting),
            Act::Thanks => "welcome",
            Act::Bye => "bye",
            Act::HowAreYou => "how_are_you",
            Act::WhoAreYou => "who_are_you",
            Act::GoodMood => "good_mood",
            Act::BadMood => "bad_mood",
            Act::Opening => "invite",
        };
        if matches!(act, Act::Opening | Act::BadMood) {
            self.pending = Some(Pending::Share);
        }
        if act == Act::Thanks {
            // "thanks" doesn't end the subject: "where did you learn that?" still works.
            return self.plain(name, &[], Intent::Talk(act));
        }
        self.say(name, Intent::Talk(act))
    }

    /// The user told me something: heard, with an offer to remember what it states.
    fn told(&mut self, line: &str, sharing: bool) -> Reply {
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

    fn remember_all(&mut self, facts: &[String]) -> io::Result<Reply> {
        let mut said = Vec::new();
        for f in facts {
            said.push(self.personal.remember(f)?);
        }
        self.last = Credit::Personal(self.personal.records.last().map(crate::Personal::origin).unwrap_or_default());
        Ok(self.plain("remembered", &[("fact", &said.join(", and that "))], Intent::Remember(facts.join(". "))))
    }
}

/// The exact rules made nothing of the line, so it may be the bare name I asked for.
fn exact_is_open(i: &Intent) -> bool {
    matches!(i, Intent::Unknown(_))
}
