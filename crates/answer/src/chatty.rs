//! Ordinary chat around the questions: what a casually spelled line says, the replies to small
//! talk, and asking what was meant when a short line is no question.

use std::io;
use std::mem::take;

use understand::question::Kind;
use understand::text::words;
use understand::{Act, question, records, spans, spelling, talk};

use crate::told::{is_question, statements};
use crate::turn::{NO_CONCEPT, Pending, question_of};
use crate::{Answerer, Credit, Intent, Reply, Tier, classify};

/// A longer line said something: that it wasn't understood is no longer "what do you mean?".
const SHORT_LINE: usize = 8;
/// Asks for something, though not with a question word.
const REQUESTS: [&str; 16] = ["tell", "explain", "describe", "define", "name", "list", "give", "show", "write", "say", "teach", "compare", "find", "calculate", "translate", "summarise"];
const OWN: [&str; 6] = ["my", "our", "mine", "ours", "myself", "your"];
/// Words of a question, wherever they stand.
const ASKING: [&str; 9] = ["what", "where", "when", "which", "who", "why", "how", "know", "wonder"];
/// Said when an answer wasn't understood or heard.
const PARDON: [&str; 9] = ["what", "huh", "pardon", "eh", "come again", "excuse me", "pardon me", "what do you mean", "say that again"];

impl Answerer {
    /// The line with stretched words and plain slips put right. What the user asks to have
    /// remembered or tells about themselves stays as they typed it.
    pub fn tidy(&self, line: &str) -> String {
        if matches!(classify(line), Intent::Remember(_) | Intent::Forget(_)) {
            return line.to_string();
        }
        let d = &self.knowledge.dictionaries;
        let known = |w: &str| if d.is_empty() { self.knowledge.names(w, true) } else { d.iter().any(|d| !d.senses(w).is_empty()) };
        let cut = spelling::unstretched(line, &known);
        let tidy = spelling::corrected(&cut, &known).unwrap_or(cut);
        let telling = || !is_question(line) && (self.pending == Some(Pending::Share) || !statements(line, false).is_empty());
        if tidy != line && talk::read(&tidy).is_none() && telling() { line.to_string() } else { tidy }
    }

    /// What a question is about, for looking it up: the name the rules found in it, else the
    /// longest stretch of it that is a known name. `None` for a line that asks nothing, and for
    /// a question about the user's own things, which no page can answer.
    pub fn subject(&self, line: &str, reply: &Reply) -> Option<String> {
        let w = words(line);
        let own = w.iter().any(|w| OWN.contains(&w.as_str())) || w.windows(2).any(|p| p[1] == "i" && ["am", "did", "have", "was"].contains(&p[0].as_str()));
        if own || self.net.find(line).is_some() {
            return None;
        }
        let ruled = question_of(&reply.intent).or_else(|| question::read(line)).map(|q| q.x);
        let ruled = ruled.or_else(|| records::read(line).map(|r| r.1));
        let named = |s: &String| !s.split(' ').any(spans::hazy) && (self.knowledge.names(s, true) || self.knowledge.dictionaries.iter().any(|d| !d.exact(s).is_empty()));
        let best = || Some(line).filter(|l| is_question(l)).and_then(|l| spans::spans(l).into_iter().filter(named).max_by_key(|s| (s.split(' ').count(), s.len())));
        ruled.filter(|x| !NO_CONCEPT.contains(&x.as_str())).or_else(best)
    }

    /// The answer from pages read online alone, for telling what such a page says.
    pub fn read_online_only(&mut self, line: &str) -> io::Result<Reply> {
        let k = &mut self.knowledge;
        let kept = (take(&mut k.graphs), take(&mut k.packs), take(&mut k.lods), take(&mut k.seed));
        let reply = self.answer_unchecked(line);
        let k = &mut self.knowledge;
        (k.graphs, k.packs, k.lods, k.seed) = kept;
        let reply = reply?;
        // A page may have a word that isn't repeated here.
        Ok(if self.net.find(&reply.text).is_some() { self.dont_know(reply.intent) } else { reply })
    }

    /// The next of a template's wordings (`name`, `name_2`, …), so that no two replies to small
    /// talk in a row are the same.
    fn vary(&mut self, name: &str) -> String {
        let numbered = |n: usize| if n == 1 { name.to_string() } else { format!("{name}_{n}") };
        let have = (2..).take_while(|n| self.templates.has(&numbered(*n))).count() + 1;
        self.chatted += 1;
        self.templates.say(&numbered((self.chatted - 1) % have + 1), &[])
    }

    fn chat(&mut self, name: &str, intent: Intent, tier: Tier) -> Reply {
        let text = self.vary(name);
        Reply { text, facts: Vec::new(), intent, tier }
    }

    pub(crate) fn say(&mut self, name: &str, intent: Intent) -> Reply {
        self.last = Credit::NoFacts;
        self.last_facts.clear();
        self.plain(name, &[], intent)
    }

    /// The reply to small talk. `offer`: what the message before offered or asked.
    pub(crate) fn small_talk(&mut self, act: Act, offer: Option<Pending>) -> Reply {
        let name = match act {
            Act::Greeting => return self.say("greeting", Intent::Greeting),
            Act::Thanks => "welcome",
            Act::Bye => "bye",
            Act::HowAreYou => "how_are_you",
            Act::WhoAreYou => "who_are_you",
            Act::GoodMood => "good_mood",
            Act::BadMood => "bad_mood",
            Act::Opening => "invite",
            Act::Ack | Act::Unsure | Act::Laugh if offer == Some(Pending::Share) => {
                self.pending = offer;
                return self.plain("listening", &[], Intent::Talk(act));
            }
            Act::Unsure if matches!(offer, Some(Pending::Remember(_) | Pending::Meant(_) | Pending::Instead(..))) => {
                self.pending = offer;
                return self.plain("offer_open", &[], Intent::Talk(act));
            }
            // These don't end the subject: "where did you learn that?" still works.
            Act::Ack => return self.chat("ack", Intent::Talk(act), Tier::Plain),
            Act::Unsure => return self.chat("unsure", Intent::Talk(act), Tier::Plain),
            Act::No => return self.chat("no", Intent::Talk(act), Tier::Plain),
            Act::Done => return self.chat("done", Intent::Talk(act), Tier::Plain),
            Act::Laugh => return self.chat("laugh", Intent::Talk(act), Tier::Plain),
            Act::Disagree => return self.plain("disagree", &[], Intent::Talk(act)),
        };
        if matches!(act, Act::Opening | Act::BadMood) {
            self.pending = Some(Pending::Share);
        }
        if act == Act::Thanks {
            return self.plain(name, &[], Intent::Talk(act));
        }
        self.say(name, Intent::Talk(act))
    }

    /// No answer: "I don't know" to a question, and to a short line that is none "what do you
    /// mean?".
    pub(crate) fn no_answer(&mut self, line: &str, reply: Reply) -> Reply {
        if !unclear(line) {
            return reply;
        }
        (self.last, self.last_facts) = (Credit::NoFacts, Vec::new());
        self.chat("unclear", Intent::Unclear(String::new()), Tier::Asked)
    }
}

fn unclear(line: &str) -> bool {
    let w = words(line);
    if PARDON.contains(&w.join(" ").as_str()) {
        return true;
    }
    let request = w.first().is_none_or(|w| REQUESTS.contains(&w.as_str())) && w.len() > 1;
    // "The door is shut" is told, not asked.
    let asks = || line.contains('?') || is_question(line) || question::read(line).or_else(|| question_of(&classify(line))).is_some_and(|q| q.kind != Kind::Property) || records::read(line).is_some();
    // "Wat is a zorb" asks too.
    let slip = w.len() > 2 && spans::hazy(&w[0]) && ["is", "are", "does", "do"].contains(&w[1].as_str());
    // "The shop is where", "has it stopped", "I want to know that".
    let asking = w.iter().any(|x| ASKING.contains(&x.as_str())) || w.first().is_some_and(|x| ["am", "has", "have", "had", "may", "shall", "might", "whose"].contains(&x.as_str()));
    w.len() <= SHORT_LINE && !request && !slip && !asking && !asks()
}

#[cfg(test)]
mod tests {
    use super::unclear;

    #[test]
    fn only_short_lines_that_ask_nothing_are_unclear() {
        for l in ["purple monkey", "romantic comedy", "two tickets please", "what?", "huh", "asdf", "the door is shut"] {
            assert!(unclear(l), "{l}");
        }
        for l in ["what is a monkey", "purple monkey?", "tell me a joke", "capital of zorbia", "wat is a zorb", "has the rain stopped", "the lamp is where", "i want to know that", "is it raining", "where was ada blick born", "the shop on the corner of our street was closed when we came"] {
            assert!(!unclear(l), "{l}");
        }
    }
}
