//! What the last question asked, kept for the next one: "what about Zorbia?" after "what is the
//! capital of Daxia?" is asked again in full, whichever source answered, and "what about now?"
//! asks for the same fact at another time. The subject stays through small talk, "where did you
//! learn that?" and a question that had no answer; another question ends it, unless that one
//! had to be looked up online first.

use std::io;

use almanac::with_the;
use understand::calendar::Moment;
use understand::records::{self, Asked};
use understand::text::{normalise, words};

use crate::{Answerer, Credit, Due, Intent, Reply, Tier, classify};

const SAME_FOR: [&str; 7] = ["what about ", "how about ", "and what about ", "and how about ", "but what about ", "and for ", "and "];
/// Words that point at something said before, or at the user's own.
const NO_NAME: [&str; 15] = ["it", "he", "she", "they", "him", "her", "them", "that", "this", "there", "my", "our", "your", "me", "you"];

/// What a question asked a record for, whether one had it or not.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Subject {
    pub asked: Asked,
    /// The place, for "is Daxton the capital of Zorbia?".
    pub whether: Option<String>,
}

impl Subject {
    pub fn of(asked: Asked) -> Self {
        Self { asked, whether: None }
    }
}

/// The time a follow-up asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Time {
    Now,
    Year(i64),
}

/// "Now", "last year", "in 2010": a time and nothing else.
pub(crate) fn time(x: &str) -> Option<Time> {
    let this = i64::from(Moment::now().date.y);
    let w = words(x);
    let w: Vec<&str> = w.iter().map(String::as_str).filter(|w| !["right", "back", "just", "in", "the", "year", "as", "of", "then", "exactly"].contains(w)).collect();
    let year = |s: &str| s.parse::<i64>().ok().filter(|y| s.len() == 4 && (1000..=this + 100).contains(y));
    match w[..] {
        ["now" | "today" | "currently" | "nowadays" | "lately" | "recently"] | ["these", "days"] | ["this"] | ["at", "moment" | "present"] | ["present" | "current"] => Some(Time::Now),
        ["last"] | ["a", "ago"] | ["one", "ago"] => Some(Time::Year(this - 1)),
        [n, "years", "ago"] => n.parse::<i64>().ok().filter(|n| (1..1000).contains(n)).map(|n| Time::Year(this - n)),
        [y] => year(y).map(Time::Year),
        _ => None,
    }
}

/// What "what about …?" names.
fn swapped(line: &str) -> Option<String> {
    let t = normalise(line);
    SAME_FOR.iter().find_map(|s| t.strip_prefix(s)).map(|x| x.trim_end_matches(" then").trim_end_matches(" though").to_string()).filter(|x| !x.is_empty())
}

/// Whether a line asks "what about …?".
pub(crate) fn named_again(line: &str) -> bool {
    swapped(line).is_some()
}

/// The question in full.
fn in_full(asked: Asked, x: &str) -> String {
    match asked {
        Asked::Born => format!("when was {x} born"),
        Asked::Died => format!("when did {x} die"),
        Asked::BornIn => format!("where was {x} born"),
        Asked::Founded => format!("when was {x} founded"),
        Asked::Founder => format!("who founded {x}"),
        Asked::Started => format!("what company did {x} found"),
        Asked::Author => format!("who wrote {x}"),
        Asked::Wrote => format!("what did {x} write"),
        Asked::Capital => format!("what is the capital of {x}"),
        Asked::CapitalOf => format!("what is {x} the capital of"),
        Asked::People => format!("how many people live in {x}"),
        Asked::In => format!("where is {x}"),
    }
}

impl Answerer {
    /// The full question "what about Zorbia?" stands for, or the answer to it.
    pub(crate) fn asked_again(&mut self, line: &str, last: Option<&Subject>) -> Option<Result<String, Reply>> {
        let x = swapped(line).filter(|x| time(x).is_none() && records::read(x).is_none() && !words(x).iter().any(|w| NO_NAME.contains(&w.as_str())))?;
        if last.is_none() && self.last == Credit::Own("credit_calendar") {
            return self.own_answer(&format!("when is {x}")).map(Err);
        }
        let Some(last) = last else {
            // Before the look-up in between: only what has an answer, else it's asked on its own.
            let (kept, true) = self.aside.clone()? else { return None };
            return self.told_again(&in_full(kept.asked, &x)).map(Err);
        };
        // "And why?" is another question, not a name.
        if !matches!(classify(&x), Intent::Unknown(_)) || ["what", "where", "when", "why", "who", "how", "which"].contains(&x.split(' ').next()?) {
            return None;
        }
        let full = in_full(last.asked, &x);
        if let Some(place) = &last.whether {
            return Some(self.told_again(&full).map_or_else(|| Ok(format!("is {x} the capital of {place}")), Err));
        }
        Some(Ok(full))
    }

    /// The answer a record or another source of names has to a full question.
    fn told_again(&mut self, full: &str) -> Option<Reply> {
        let r = self.recorded(full, false).or_else(|| self.capital(full))?;
        self.read = Some(full.to_string());
        Some(r)
    }

    /// What this turn leaves for "what about …?" next. `before`: what was asked until now.
    pub(crate) fn keep_subject(&mut self, before: Option<Subject>, reply: &Reply) {
        if self.record.is_some() {
            return;
        }
        // "Where is …?" is also asked of common things, which `History` sees to.
        let read = self.read.as_deref().and_then(records::read).filter(|r| r.0 != Asked::In);
        if let Some((asked, _)) = read {
            self.record = Some(Subject::of(asked));
        } else if self.read.is_none() && !matches!(reply.intent, Intent::Remember(_) | Intent::Forget(_)) {
            self.record = before;
        } else {
            self.aside = before.map(|b| (b, false));
        }
    }

    /// The question was looked up online, so it doesn't end what was asked before it.
    pub(crate) fn resumed(&mut self) {
        if let Some(a) = &mut self.aside {
            a.1 = true;
        }
    }

    /// Answers `question` again, once `name` was looked up online for it.
    pub fn answer_looked_up(&mut self, question: &str, name: &str) -> io::Result<Reply> {
        let aside = self.aside.clone();
        let reply = self.answer(question)?;
        // "When was it founded?" next is about what was looked up.
        self.looked_up(name);
        self.aside = aside;
        self.resumed();
        Ok(reply)
    }

    /// "What about now?", "and in 2010?" after a question a record answered: the same fact at
    /// that time, or what year the newest one is from.
    pub(crate) fn at_time(&mut self, line: &str, last: Option<&Subject>) -> Option<Reply> {
        let t = normalise(line);
        let t = ["and ", "but ", "so "].iter().find_map(|s| t.strip_prefix(s)).unwrap_or(&t);
        let asked = ["what about ", "how about ", "what is it ", "what was it ", "how many is it ", "how many was it ", "how many are there ", "how many were there "].iter().find_map(|s| t.strip_prefix(s)).unwrap_or(t);
        let when = time(asked)?;
        let last = last?.clone();
        let name = self.history.last()?.x.clone();
        let full = in_full(last.asked, &name);
        self.record = Some(last.clone());
        self.read = Some(full.clone());
        let found = if last.asked == Asked::People { self.recorded(&full, false) } else { None };
        let dated = found.as_ref().and_then(|r| Some((r.facts.first()?.to.split_once(';')?.1.parse::<i64>().ok()?, r.facts.first()?.from.clone())));
        let (Some(mut r), Some((year, x))) = (found, dated) else {
            // It has no time of its own: nothing is known of another one.
            let mut r = self.dont_know(Intent::Unknown(normalise(line)));
            r.text = self.templates.say(if when == Time::Now { "time_as_told" } else { "time_unknown" }, &[]);
            r.tier = Tier::Asked;
            return Some(r);
        };
        if when == Time::Year(year) {
            return Some(r);
        }
        let n = crate::records_say::grouped(r.facts[0].to.split(';').next().unwrap_or_default());
        let vars = [("x", with_the(&x)), ("n", n), ("y", year.to_string())];
        let vars = vars.each_ref().map(|(k, v)| (*k, v.as_str()));
        r.text = self.templates.say("count_newest", &vars);
        if let Time::Year(y) = when {
            r.text = format!("{} {}", self.templates.say("count_none", &[("y", &y.to_string())]), r.text);
        }
        // A newer one may be on a page; one for a year that is past won't be.
        let newer = match when {
            Time::Now => year < i64::from(Moment::now().date.y),
            Time::Year(y) => y > year,
        };
        if newer {
            r.tier = Tier::DontKnow;
            r.intent = Intent::Unknown(full);
        }
        self.doubt = Due::No;
        Some(r)
    }

    /// Whether the last reply offers to look for a newer count than the one it told.
    pub fn wants_newer(&self, reply: &Reply) -> bool {
        reply.tier == Tier::DontKnow && !reply.facts.is_empty() && matches!(self.last, Credit::Sources(_)) && self.record.as_ref().is_some_and(|s| s.asked == Asked::People)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_and_names() {
        let this = i64::from(Moment::now().date.y);
        for (x, want) in [("now", Time::Now), ("right now", Time::Now), ("today", Time::Now), ("this year", Time::Now), ("last year", Time::Year(this - 1)), ("in 2010", Time::Year(2010)), ("back in 1990", Time::Year(1990)), ("10 years ago", Time::Year(this - 10))] {
            assert_eq!(time(x), Some(want), "{x}");
        }
        assert!(["london", "now tv", "the 2010 cup", "last supper", "", "in 20"].iter().all(|x| time(x).is_none()));
        assert_eq!(swapped("And what about New Zorbia then?").as_deref(), Some("new zorbia"));
        assert_eq!(swapped("what is zorbia"), None);
    }
}
