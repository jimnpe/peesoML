//! What needs no stored fact: sums and the machine's clock. Also "where did you learn that?",
//! and two questions asked in one line.

use std::io;

use understand::askday::{self, Wants};
use understand::asknow::{self, Now};
use understand::calendar::{Date, Moment};
use understand::holiday::{Holiday, Note};
use understand::{question, records};
use understand::{History, sums};

use crate::article::with_article;
use crate::render::subject;
use crate::turn::question_of;
use crate::{Answerer, Credit, Intent, Reply, Tier, classify, templates};

/// How a second question in the same line starts.
const ASKS: [&str; 10] = ["what", "where", "why", "how", "who", "is", "are", "does", "do", "can"];

/// "what is a doctor and what do they do": both halves, when each is a question of its own.
/// "what do cats and dogs have in common" has only one.
fn halves(line: &str) -> Option<(&str, &str)> {
    let lower = line.to_ascii_lowercase();
    lower.match_indices(" and ").find_map(|(at, _)| {
        let (first, second) = (line[..at].trim_end_matches([',', '?', ' ']), &line[at + 5..]);
        let starts = lower[at + 5..].split_whitespace().next().is_some_and(|w| ASKS.contains(&w.trim_end_matches("'s")));
        let asks = |s: &str| question::read(s).is_some() || records::read(s).is_some() || History::asks_more(s) || question_of(&classify(s)).is_some();
        (starts && asks(first) && asks(second)).then_some((first, second))
    })
}

impl Answerer {
    /// The answer to a sum or a question for the clock.
    pub(crate) fn own_answer(&mut self, line: &str) -> Option<Reply> {
        let (text, credit) = if let Some(n) = sums::work_out(line) {
            (self.templates.say("sum", &[("n", &sums::show(n))]), "credit_sum")
        } else if let Some((wants, h)) = askday::read(line, Moment::now(), self.home()) {
            (self.holiday(wants, &h, Moment::now().date), "credit_calendar")
        } else {
            let now = asknow::read(line, Moment::now())?;
            let text = match &now {
                Now::Time(t) => self.templates.say("time", &[("t", t)]),
                Now::Date(day, date) if day.is_empty() => self.templates.say("date", &[("date", date)]),
                Now::Date(day, date) => self.templates.say("date_of", &[("x", day), ("date", date)]),
                Now::Month(m) => self.templates.say("month", &[("m", m)]),
                Now::Year(y) => self.templates.say("year", &[("y", y)]),
                Now::Until(day, 1) => self.templates.say("until_one", &[("x", day)]),
                Now::Until(day, n) => self.templates.say("until", &[("x", day), ("n", &n.to_string())]),
            };
            (text, "credit_clock")
        };
        self.last = Credit::Own(credit);
        self.last_facts.clear();
        Some(Reply { text, facts: Vec::new(), intent: Intent::Worked, tier: Tier::Plain })
    }

    /// The user's country: as set or looked up, else the one whose crisis line is given.
    fn home(&self) -> Option<&str> {
        self.country.as_deref().or(self.place.line.map(|l| l.code))
    }

    fn holiday(&self, wants: Wants, h: &Holiday, today: Date) -> String {
        let date = h.date.long();
        let vars = |span: &str| [("x", h.name.clone()), ("date", date.clone()), ("span", span.to_string())];
        let say = |name: &str, span: &str| self.templates.say(name, &vars(span).each_ref().map(|(k, v)| (*k, v.as_str())));
        let text = match h.date.days() - today.days() {
            0 => say("holiday_today", ""),
            1 => say("holiday_tomorrow", ""),
            ..0 => say("holiday_was", ""),
            _ if wants == Wants::Date => say("holiday_is", ""),
            _ => say("holiday_until", &askday::span(wants, today, h.date)),
        };
        match h.note {
            Note::None => text,
            Note::Eve => format!("{text} {}", say("holiday_eve", "")),
            Note::Moon => format!("{text} {}", say("holiday_moon", "")),
        }
    }

    /// Both answers to two questions in one line. "They" in the second is the first one's thing.
    pub(crate) fn two_parts(&mut self, line: &str) -> io::Result<Option<Reply>> {
        let Some((first, second)) = halves(line) else { return Ok(None) };
        let mut a = self.turn(first)?;
        a.text = with_article(&a.text, first, subject(&a.intent));
        let (credit, facts) = (self.last.clone(), self.last_facts.clone());
        let (asked, doubt) = (self.pending.clone(), self.doubt);
        let mut b = self.steps(second)?;
        b.text = with_article(&b.text, second, subject(&b.intent));
        self.doubt = self.doubt.max(doubt);
        let known = |r: &Reply| !matches!(r.tier, Tier::DontKnow | Tier::Asked);
        if !known(&a) && !known(&b) {
            // One question back at a time: the first.
            if a.tier == Tier::Asked {
                self.pending = asked;
                return Ok(Some(a));
            }
            return Ok(Some(b));
        }
        if !known(&b) {
            // What it would have asked back isn't said, so nothing answers it.
            self.pending = None;
        }
        self.last = match (credit, self.last.clone()) {
            (Credit::Sources(mut x), Credit::Sources(y)) => {
                x.extend(y.into_iter().filter(|s| !x.contains(s)).collect::<Vec<_>>());
                Credit::Sources(x)
            }
            (x, Credit::NoFacts) => x,
            (_, y) => y,
        };
        self.last_facts = facts.into_iter().chain(std::mem::take(&mut self.last_facts)).collect();
        // One "I don't know" must say which half it is about.
        let missing = |s: &str| self.templates.say("unknown_part", &[("q", s.trim_end_matches(['?', '.', ' ']))]);
        let text = match (known(&a), known(&b)) {
            (true, true) => format!("{} {}", a.text, b.text),
            (true, false) => format!("{} {}", a.text, missing(second)),
            _ => format!("{} {}", missing(first), b.text),
        };
        let tier = if known(&b) { b.tier } else { a.tier };
        // Neither half's question covers both halves' facts, so nothing may rephrase them as one.
        Ok(Some(Reply { text, facts: a.facts.into_iter().chain(b.facts).collect(), intent: Intent::Worked, tier }))
    }

    /// "Where did you learn that?"
    pub(crate) fn credit(&self, intent: Intent) -> Reply {
        let (name, sources) = match &self.last {
            Credit::Sources(s) => ("credit", templates::join(s)),
            Credit::Personal(o) => ("credit_personal", o.clone()),
            Credit::Own(name) => (*name, String::new()),
            Credit::NoFacts => ("credit_none", String::new()),
            Credit::Nothing => ("credit_nothing", String::new()),
        };
        self.plain(name, &[("sources", &sources)], intent)
    }
}

#[cfg(test)]
mod tests {
    use super::halves;

    #[test]
    fn splits_only_two_whole_questions() {
        assert_eq!(halves("what is a doctor and what do they do?"), Some(("what is a doctor", "what do they do?")));
        assert_eq!(halves("What is rust, and where is it found"), Some(("What is rust", "where is it found")));
        for l in ["what do cats and dogs have in common", "what is salt and pepper", "what is love and what", "is it cold and wet", "bread and what is it"] {
            assert_eq!(halves(l), None, "{l}");
        }
    }
}
