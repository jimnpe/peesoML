//! What the classifier's guess leads to. Small talk it is sure of gets its usual line. A
//! question it recognises is asked back in plain words, and only when that plain question has
//! an answer; the user decides whether it was meant.

use std::io;

use understand::guess::{Guesser, NONE, builtin};
use understand::question::{self, Kind, Question};
use understand::spans;
use understand::text::words;
use understand::Act;

use crate::told::is_question;
use crate::turn::Pending;
use crate::{Answerer, Credit, Intent, Reply, Tier};

/// How sure the classifier must be. The first two are the first steps above every wrong guess on
/// the dev halves and the validation parts of CLINC150 and MASSIVE.
const SURE_TALK: f32 = 0.95;
/// Higher for questions about peesoML: people ask about bots, names and help in general too.
const SURE_ABOUT_ME: f32 = 0.998;
/// Less sure than that, it asks whether peesoML was meant.
const ASK_ABOUT_ME: f32 = 0.7;
/// Words of a question about who or what peesoML is.
const WHO: [&str; 16] = ["who", "what", "name", "named", "called", "bot", "robot", "human", "person", "real", "machine", "computer", "program", "made", "created", "alive"];
const ME: [&str; 7] = ["you", "your", "yours", "yourself", "u", "ur", "ai"];
const SURE_ASK: f32 = 0.5;
/// Added to what a word says about the kind of question when it is probably no concept.
const HAZY: f32 = 2.0;
/// Longer lines are stories, not questions.
const MAX_WORDS: usize = 16;
/// How many possible concepts are tried.
const TRIES: usize = 4;

pub(crate) fn act(line: &str) -> Option<Act> {
    let g = Some(line).filter(|l| words(l).len() <= MAX_WORDS).map(|l| builtin().guess(l)).filter(|g| g.p >= SURE_TALK)?;
    Some(match g.class.as_str() {
        "greeting" => Act::Greeting,
        "bye" => Act::Bye,
        "thanks" => Act::Thanks,
        "howareyou" => Act::HowAreYou,
        "whoareyou" if g.p >= SURE_ABOUT_ME && addressed(line) => Act::WhoAreYou,
        "opening" => Act::Opening,
        _ => return None,
    })
}

fn kind(class: &str) -> Option<Kind> {
    Some(match class {
        "what" => Kind::What,
        "used" => Kind::UsedFor,
        "where" => Kind::Where,
        "effects" => Kind::Effects,
        "causes" => Kind::Causes,
        "opposite" => Kind::Opposite,
        "whatif" => Kind::WhatIf,
        "common" => Kind::Common,
        "property" => Kind::Property,
        _ => return None,
    })
}

/// The stretches of the line that may be the concept, likeliest first: words that say nothing
/// about the kind of question, and the longest such stretch before its parts.
fn concepts(g: &Guesser, line: &str, class: &str, mistyped: impl Fn(&str) -> bool) -> Vec<String> {
    let mut found: Vec<(f32, String)> = spans::spans(line).into_iter().map(|s| (s.split(' ').map(|w| g.pull(w, class) + if mistyped(w) { HAZY } else { 0.0 }).fold(f32::MIN, f32::max), s)).collect();
    found.sort_by(|a, b| a.0.total_cmp(&b.0));
    found.into_iter().take(TRIES).map(|f| f.1).collect()
}

/// The two likeliest concepts that don't overlap, in the order they were said.
fn pair<'a>(line: &str, found: &'a [String]) -> Option<(&'a str, &'a str)> {
    let line = format!(" {} ", words(line).join(" "));
    let at = |s: &str| line.find(&format!(" {s} "));
    let single = |s: &&String| !s.contains(' ');
    let mut two = found.iter().filter(single);
    let (a, b) = (two.next()?, two.next()?);
    Some(if at(a)? < at(b)? { (a, b) } else { (b, a) })
}

/// "How do I build a bot?" is about bots, not about this one.
fn addressed(line: &str) -> bool {
    words(line).iter().any(|w| ME.contains(&w.as_str()))
}

/// Whether `q` asks what the line asked: the line is a question, and no word of it that says
/// something is left out. "Tall" is close to a word of the grammar, but a word of its own.
fn keeps(line: &str, q: &Question, is_word: impl Fn(&str) -> bool) -> bool {
    let w = words(line);
    let kept: Vec<&str> = q.x.split(' ').chain(q.y.split(' ')).collect();
    let asks = line.trim_end().ends_with('?') || w.first().is_some_and(|f| is_question(f) || spans::hazy(f));
    asks && w.iter().all(|x| kept.contains(&x.as_str()) || spans::is_cue(x) || spans::said_around(x) && !is_word(x))
}

/// The plain question with the articles the user typed: "a kettle", not "kettle".
pub(crate) fn as_typed(line: &str, q: &Question, plain: String) -> String {
    let line = format!(" {} ", words(line).join(" "));
    [&q.x, &q.y].into_iter().filter(|x| !x.is_empty()).fold(plain, |p, x| match ["a", "an", "the"].iter().find(|a| line.contains(&format!(" {a} {x} "))) {
        Some(a) => p.replacen(x.as_str(), &format!("{a} {x}"), 1),
        None => p,
    })
}

impl Answerer {
    /// "Did you mean …?", when the classifier recognises a question that has an answer.
    pub(crate) fn did_you_mean(&mut self, line: &str) -> io::Result<Option<Reply>> {
        let g = builtin();
        // "What books did Common write?" is a question about Common: nothing to guess at, and
        // the name is no word of the question.
        if words(line).len() > MAX_WORDS || self.kind_subject(line).is_some() {
            return Ok(None);
        }
        // The grammar understood it: there is just no answer.
        let known = |x: &str| self.knowledge.names(x, false);
        if question::read(line).is_some_and(|q| known(&q.x) && (q.y.is_empty() || known(&q.y))) {
            return Ok(None);
        }
        let guess = g.guess(line);
        if guess.class == "whoareyou" && guess.p >= ASK_ABOUT_ME && addressed(line) && words(line).iter().any(|w| WHO.contains(&w.as_str())) {
            return Ok(Some(self.ask_meant("who are you?".into())));
        }
        let Some(kind) = kind(&guess.class).filter(|_| guess.p >= SURE_ASK && guess.class != NONE) else { return Ok(None) };
        // Nothing is guessed about groups of people.
        if spans::spans(line).iter().any(|s| self.knowledge.group(s)) {
            return Ok(None);
        }
        let mut found = concepts(g, line, &guess.class, |w| self.mistyped(w));
        // "How tall is the tower?" isn't about "tall".
        let measure = words(line).windows(3).find(|p| p[0] == "how" && ["is", "are", "was", "were", "does", "do", "did"].contains(&p[2].as_str())).map(|p| p[1].clone());
        found.retain(|x| Some(x) != measure.as_ref());
        // Never a part of a known name: "nuclear engineering" isn't about "nuclear".
        let names: Vec<String> = spans::spans(line).into_iter().filter(|s| s.contains(' ') && self.knowledge.names(s, true)).collect();
        found.retain(|x| !names.iter().any(|n| n != x && format!(" {n} ").contains(&format!(" {x} "))));
        let asked: Vec<Question> = if matches!(kind, Kind::Common | Kind::Property) {
            pair(line, &found).map(|(x, y)| Question::new(kind, x, y)).into_iter().collect()
        } else {
            found.iter().map(|x| Question::new(kind, x, "")).collect()
        };
        for q in asked {
            if !keeps(line, &q, |w| self.knowledge.dictionaries.iter().any(|d| !d.exact(w).is_empty())) {
                continue;
            }
            let plain = q.plain();
            if self.has_answer(&plain)? {
                let mut r = self.ask_meant(plain.clone());
                r.text = self.templates.say("did_you_mean", &[("q", &as_typed(line, &q, plain))]);
                return Ok(Some(r));
            }
        }
        Ok(None)
    }

    /// Whether the plain question has an answer from facts. Leaves no trace of having asked.
    pub(crate) fn has_answer(&mut self, plain: &str) -> io::Result<bool> {
        let topics = self.topics.clone();
        let r = self.answer_unchecked(plain)?;
        self.topics = topics;
        self.last = Credit::NoFacts;
        self.last_facts.clear();
        Ok(r.tier == Tier::Plain)
    }

    pub(crate) fn ask_meant(&mut self, plain: String) -> Reply {
        let text = self.templates.say("did_you_mean", &[("q", &plain)]);
        self.pending = Some(Pending::Meant(plain.clone()));
        Reply { text, facts: Vec::new(), intent: Intent::Unclear(plain), tier: Tier::Asked }
    }
}
