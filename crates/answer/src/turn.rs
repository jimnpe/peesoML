//! One turn of the conversation, cheapest step first; each step runs only when the one before
//! it had no answer:
//!
//! 1. an answer to what I just asked or offered ("yes", or the name of the thing meant)
//! 2. small talk, and follow-ups that lean on the last questions (a few string checks)
//!    then sums, the clock, and two questions in one line (see `own`)
//!    then what a record says of someone or something by name (`records`)
//!    then a question that points at something nobody named (`asks`)
//! 3. what a word means, when that is asked (`define`), then the exact rules (`answer_unchecked`)
//! 4. other wordings of the same questions in the plain wording, and "what is X?" by dictionary
//! 5. the same question about a word close in meaning: asked back, or answered when the user
//!    confirmed that word before (`similar`)
//!    and a request to do something peesoML can't (`asks`)
//! 6. small talk the classifier recognises
//! 7. something the user tells about themselves: an offer to remember it
//! 8. a question the classifier recognises: "Did you mean …?"
//! 9. no answer: "I don't know", or for a short line that asks nothing "what do you mean?"
//!    (`chatty`)
//!
//! See the `understand` crate for the rules.

use std::io;

use understand::question::{self, Kind, Question};
use understand::records;
use understand::text::normalise;
use understand::{History, Resolved, talk};

use crate::asks::{core, filled};
use crate::parse::{parse, second_person};
use crate::records::again;
use crate::told::{is_question, statements};
use crate::{Answerer, Credit, Intent, Personal, Reply, Tier, classify, guess};

/// What the next message may answer. It lasts one turn.
#[derive(Clone, Debug, PartialEq)]
pub enum Pending {
    /// "Go ahead": the next message is what the user wanted to share.
    Share,
    /// "Want me to remember that …?"
    Remember(Vec<String>),
    /// "What do you mean by it?": the question waiting for its concept.
    Which(Kind),
    /// The same for any other question, and the word in it that the name replaces.
    Named(String, String),
    /// "Did you mean …?": the plain question.
    Meant(String),
    /// "Did you mean …?" with another word: what was said, what was meant, the plain question.
    Instead(String, String, String),
}

/// Words that name no concept of their own: the plain rules would look up the word itself.
pub(crate) const NO_CONCEPT: [&str; 18] =
    ["what", "it", "they", "them", "that", "those", "these", "you", "he", "she", "him", "her", "who", "me", "us", "we", "i", "this"];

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

    /// A new conversation with the same person, or one that is taken up again: nothing said in
    /// another one counts here, and what was remembered there is no longer this one's to drop.
    /// `before` is what the user said earlier in this one, `replied` the last reply they got. A
    /// crisis in it still counts; else the last questions are read again (see `retell`).
    pub fn new_conversation(&mut self, before: &[String], replied: &str) -> io::Result<()> {
        self.reset_topics();
        self.chatted = 0;
        self.last = Credit::Nothing;
        self.record = None;
        self.personal.session.clear();
        self.aliases.keep_session();
        self.crisis_before(before);
        if self.crisis.is_none() { self.retell(before, replied) } else { Ok(()) }
    }

    /// Where the last answer came from, by name.
    pub fn sources(&self) -> Vec<String> {
        match &self.last {
            Credit::Sources(s) => s.clone(),
            Credit::Personal(origin) => vec![origin.clone()],
            Credit::Nothing | Credit::Own(_) | Credit::NoFacts => Vec::new(),
        }
    }

    /// Whether the last answer rests on a source, not on what the user told or on no fact at all.
    pub fn is_sourced(&self) -> bool {
        matches!(self.last, Credit::Sources(_))
    }

    pub(crate) fn turn(&mut self, line: &str) -> io::Result<Reply> {
        (self.read, self.told_for) = (None, None);
        let recent = self.topics.iter().flatten().cloned().collect();
        let mut reply = self.steps(line)?;
        if let Intent::IsProperty(x, y) = &reply.intent {
            reply.text = self.said_whether(line, x, y, reply.text);
        }
        let asked = match &reply.intent {
            Intent::Remember(s) => Some(Question::new(Kind::What, &parse(s).subject, "")).filter(|q| !q.x.is_empty()),
            i => question_of(i),
        };
        if let Some(q) = asked {
            self.history.push(q);
        }
        let (told, read) = (self.told_for.take(), self.read.clone());
        self.trace = Some(self.trace_of(read.clone().unwrap_or_else(|| line.to_string()), &reply, recent));
        if let Some(line) = read {
            self.note_topic(&line, &reply, told);
        }
        Ok(reply)
    }

    pub(crate) fn steps(&mut self, line: &str) -> io::Result<Reply> {
        let exact = classify(line);
        let last_record = self.record.take();
        // Commands about memory, credit and flags are never small talk or follow-ups.
        let command = matches!(exact, Intent::Remember(_) | Intent::Forget(_) | Intent::Credit | Intent::Wrong(_) | Intent::Slang(_));
        let mut line = line.to_string();
        let offer = self.pending.take();
        match offer.clone() {
            Some(Pending::Remember(facts)) if !command => match talk::yes_no(&line) {
                Some(true) => return self.remember_all(&facts),
                Some(false) => return Ok(self.say("declined", Intent::Declined)),
                None => {}
            },
            Some(Pending::Meant(plain)) if !command => match talk::yes_no(&line) {
                Some(true) => line = plain,
                Some(false) => return Ok(self.say("declined", Intent::Declined)),
                None => {}
            },
            Some(Pending::Instead(said, meant, plain)) if !command => match talk::yes_no(&line) {
                Some(true) => {
                    self.aliases.add(&said, &meant)?;
                    line = plain;
                }
                Some(false) => return Ok(self.say("declined", Intent::Declined)),
                None => {}
            },
            Some(Pending::Which(kind)) if !command && exact_is_open(&exact) && talk::read(&line).is_none() => {
                if let Some(q) = History::complete(kind, &line) {
                    line = q.plain();
                }
            }
            Some(Pending::Named(question, word)) if !command && exact_is_open(&exact) && talk::read(&line).is_none() => {
                if let Some(q) = filled(&question, &word, &line) {
                    line = q;
                }
            }
            Some(Pending::Share) if !command && !is_question(&line) && talk::read(&line).is_none() => return Ok(self.told(&line, true)),
            _ => {}
        }
        if command {
            return self.answer_unchecked(&line);
        }
        if let Some(act) = talk::read(&line).filter(|_| exact != Intent::Frustration) {
            return Ok(self.small_talk(act, offer));
        }
        // "Thanks. And what's a lamp?": only the part that matters is read.
        let mut polite = None;
        if let Some((text, act)) = core(&line) {
            (line, polite) = (text, act);
            if matches!(classify(&line), Intent::Remember(_) | Intent::Forget(_) | Intent::Credit) {
                return self.answer_unchecked(&line);
            }
        }
        if let Some(r) = self.own_answer(&line) {
            return Ok(r);
        }
        match self.lean(&line) {
            Some(Ok(full)) => line = full,
            Some(Err(ask)) => return Ok(ask),
            None => {}
        }
        if let Some(r) = self.two_parts(&line)? {
            return Ok(r);
        }
        self.read = Some(line.clone());
        if let Some(r) = self.others_asked(&line) {
            return Ok(r);
        }
        let recorded = last_record.is_some();
        let whether = self.capital_whether(&line);
        if let Some(r) = whether.or_else(|| self.recorded(&line, last_record, false)).or_else(|| self.capital(&line)) {
            return Ok(r);
        }
        if let Some(r) = self.lacking(&line, recorded) {
            return Ok(r);
        }
        // "What about Zorbia?" repeats what the record was asked, or nothing.
        if recorded && records::read(&line).is_none() && again(&line) {
            return Ok(self.dont_know(Intent::Unknown(normalise(&line))));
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
        // "What is my tax rate?" is about the user, not about tax rates.
        if let Intent::WhatIs(x) | Intent::Where(x) = classify(&line)
            && ["my", "our", "your"].iter().any(|own| normalise(&line).ends_with(&format!(" {own} {x}")))
        {
            let intent = classify(&line);
            return Ok(match self.recall(&line, intent.clone()) {
                Some(r) => r,
                None => self.dont_know(intent),
            });
        }
        if let Some(r) = self.meaning_asked(&line) {
            return Ok(r);
        }
        let empty = question_of(&classify(&line)).is_some_and(|q| NO_CONCEPT.contains(&q.x.as_str()));
        let mut first = if empty { None } else { Some(self.answer_unchecked(&line)?) };
        if let Some(r) = first.take_if(|r| r.tier != Tier::DontKnow) {
            return Ok(self.better_defined(r, &line));
        }
        if let Some(q) = question::read(&line).filter(|q| !NO_CONCEPT.contains(&q.x.as_str())) {
            let plain = q.plain();
            if normalise(&plain) != normalise(&line) {
                let r = self.answer_unchecked(&plain)?;
                if r.tier != Tier::DontKnow {
                    return Ok(self.better_defined(r, &line));
                }
                first = Some(r);
            }
        }
        if let Some(r) = self.recorded(&line, None, true) {
            return Ok(r);
        }
        let what = first.as_ref().and_then(|r| question_of(&r.intent)).filter(|q| q.kind == Kind::What);
        if let Some(r) = what.filter(|q| !self.also_a_name(&q.x, &line)).and_then(|q| self.define(&q.x, &line, true)) {
            return Ok(r);
        }
        // Nothing is guessed about a line with a blocked word: the safety net answers it.
        if self.net.find(&line).is_some() {
            return Ok(first.unwrap_or_else(|| self.dont_know(Intent::Unknown(normalise(&line)))));
        }
        if let Some(r) = self.cannot(&line) {
            return Ok(r);
        }
        if let Some(r) = self.similar(&line)? {
            return Ok(r);
        }
        if let Some(act) = guess::act(&line) {
            return Ok(self.small_talk(act, None));
        }
        if !statements(&line).is_empty() && !is_question(&line) {
            return Ok(self.told(&line, false));
        }
        if let Some(r) = self.did_you_mean(&line)? {
            return Ok(r);
        }
        let none = first.unwrap_or_else(|| self.dont_know(Intent::Unknown(normalise(&line))));
        Ok(self.no_answer(&line, none, polite))
    }
}

/// The exact rules made nothing of the line, so it may be the bare name I asked for.
fn exact_is_open(i: &Intent) -> bool {
    matches!(i, Intent::Unknown(_))
}
