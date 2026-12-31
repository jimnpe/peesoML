//! What peesoML says to someone who may be thinking of suicide (`understand::crisis` finds it):
//! the crisis line of the country they are in, and the emergency number.
//!
//! - It comes before every other step and every command ("report this, …", "forget that …"). The
//!   message is not remembered, logged as missed, queued, or searched for online. The numbers are
//!   built in; the most that can go over the network is a request that shows the IP address, never what was said.
//! - The country is the one that was set (`peeso-cli setup`, `--country`, `PEESO_COUNTRY`), else the one the
//!   machine's time zone belongs to, corrected by the IP address: `chat` looks that up at the
//!   moment of a crisis, after showing the reply, and `located` says what to add. The reply names it, so a wrong guess shows, and the next
//!   message can name another one.
//! - For a country not in the list it gives the emergency services and an international
//!   directory, never another country's number.
//! - The conversation is dropped: recent questions and topics, what it was told to remember in
//!   this session, and (in `chat`) what the session logged as missed or queued.
//! - Every later message in the session gets the line again, kindly, and nothing else, until the
//!   user says "start over" (it may have misunderstood) or opens a new chat.

use std::io;

use understand::crisis::{Who, read};
use understand::text::normalise;

use crate::{Answerer, Credit, Intent, Reply, Templates, Tier};

const LINES: &str = include_str!("../../../data/crisis/lines.tsv");
const ZONES: &str = include_str!("../../../data/crisis/zones.tsv");
/// The wordings that come with peesoML, for a templates file that lacks the crisis ones.
const WORDINGS: &str = include_str!("../../../data/answer.lang");
/// Most words of a message that only names a country ("I'm in New Zealand right now").
const NAMING: usize = 7;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Line {
    pub code: &'static str,
    pub country: &'static str,
    names: &'static str,
    pub what: &'static str,
    pub emergency: &'static str,
}

fn rows(text: &'static str) -> impl Iterator<Item = Vec<&'static str>> {
    text.lines().filter(|l| !l.is_empty() && !l.starts_with('#')).map(|l| l.split('\t').collect())
}

pub fn lines() -> impl Iterator<Item = Line> {
    rows(LINES).filter(|r| r[1] == "suicide").map(|r| Line { code: r[0], country: r[2], names: r[3], what: r[4], emergency: r[5] })
}

/// What to do in the country `code` for help of `kind` ("sex", "family", "trafficking",
/// "child"), where a number could be checked.
pub(crate) fn of_kind(code: &str, kind: &str) -> Option<&'static str> {
    rows(LINES).find(|r| r[0] == code && r[1] == kind).map(|r| r[4])
}

/// The line for a country code or name ("US", "canada").
pub fn of_country(name: &str) -> Option<Line> {
    let n = normalise(name);
    lines().find(|l| l.code.eq_ignore_ascii_case(&n) || l.names.split(',').any(|x| x == n))
}

/// The country a short message names. "us" is a word too, so codes don't count here.
pub(crate) fn named(line: &str) -> Option<Line> {
    let t = format!(" {} ", normalise(line).replace(',', " "));
    if t.split_whitespace().count() > NAMING {
        return None;
    }
    let hits = lines().flat_map(|l| l.names.split(',').map(move |n| (n, l)));
    // The longest name wins: "northern ireland" is not "ireland".
    hits.filter(|(n, _)| t.contains(&format!(" {n} ")) && (*n != "us" || t.trim_end().ends_with(" us"))).max_by_key(|(n, _)| n.len()).map(|(_, l)| l)
}

fn of_zone(zone: &str) -> Option<Line> {
    let code = rows(ZONES).find(|r| r[0] == zone)?[1];
    lines().find(|l| l.code == code)
}

/// The machine's time zone name: `TZ`, else where /etc/localtime points.
fn zone() -> Option<String> {
    if let Ok(tz) = std::env::var("TZ")
        && !tz.is_empty()
    {
        return Some(tz.trim_start_matches(':').to_string());
    }
    let link = fs_err::read_link("/etc/localtime").ok()?;
    link.to_str()?.split_once("zoneinfo/").map(|(_, z)| z.to_string())
}

/// The line for where this machine is. A country that was set but isn't in the list gets none:
/// the time zone must not overrule it.
pub fn here(set: Option<&str>) -> Place {
    let line = match set {
        Some(c) => of_country(c),
        None => zone().and_then(|z| of_zone(&z)),
    };
    Place { line, basis: if set.is_some() { Basis::Told } else { Basis::Guess }, may_look_up: false }
}

/// How the country is known.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Basis {
    /// The time zone, or nothing.
    #[default]
    Guess,
    /// A lookup is about to correct or confirm it.
    Looking,
    /// The IP address, with nothing against it.
    Found,
    /// The IP address and the time zone disagree.
    Disputed,
    /// Set beforehand, or named in the chat: nothing found out later replaces it.
    Told,
}

/// Whose line a crisis reply gives.
#[derive(Clone, Copy, Debug, Default)]
pub struct Place {
    pub line: Option<Line>,
    basis: Basis,
    /// Whether a crisis may look the country up from the IP address.
    pub may_look_up: bool,
}

impl Place {
    /// Whether the last reply was a guess that a lookup should check. True once.
    pub fn wants_lookup(&mut self) -> bool {
        self.basis == Basis::Looking && std::mem::replace(&mut self.may_look_up, false)
    }

    fn uncertain(&self) -> bool {
        matches!(self.basis, Basis::Guess | Basis::Disputed)
    }
}

impl Answerer {
    /// Whose crisis the line shows, wherever in it that is and whatever command or answer it is
    /// part of. Everything that reads a line before [`Answerer::answer`] asks this first.
    pub fn crisis_in(&self, line: &str) -> Option<Who> {
        self.suicide_in(line).or_else(|| self.abuse_in(line).map(|d| d.who))
    }

    /// The same for suicide and self-harm alone.
    pub(crate) fn suicide_in(&self, line: &str) -> Option<Who> {
        read(line).or_else(|| read(&self.respelled(line)))
    }

    /// Whether this conversation has had a crisis that isn't over.
    pub fn in_crisis(&self) -> bool {
        self.crisis.is_some()
    }

    /// What was told in this conversation goes now, also while a backup is made.
    fn drop_told(&mut self) -> io::Result<()> {
        if !self.personal.session.is_empty() {
            maintenance::end_early()?;
        }
        for id in self.personal.session.clone() {
            self.personal.delete(id, "drop-conversation")?;
        }
        self.aliases.drop_session()
    }

    /// What was said and told so far goes, as far as the files allow.
    pub(crate) fn forget_for_safety(&mut self) {
        self.reset_topics();
        // Whatever happens to the files, the reply to this one comes.
        if let Err(e) = self.drop_told() {
            eprintln!("(what was told in this chat could not be deleted: {e})");
        }
    }

    /// The reply when `line` is, or follows, a message from someone in crisis.
    pub(crate) fn crisis_first(&mut self, line: &str) -> io::Result<Option<Reply>> {
        if let Some(who) = self.suicide_in(line) {
            self.forget_for_safety();
            self.crisis = Some(who);
            if self.place.basis == Basis::Guess && self.place.may_look_up {
                self.place.basis = Basis::Looking;
            }
            let mut reply = self.crisis_reply(if who == Who::Me { "crisis_self" } else { "crisis_other" });
            // Both at once: the suicide line stays first.
            if let Some(d) = self.abuse_in(line) {
                reply.text = format!("{} {}", reply.text, self.abuse_lines(&d.kinds));
                self.helped = Some(d);
            }
            return Ok(Some(reply));
        }
        if self.crisis.is_none() {
            return Ok(self.abuse_first(line));
        }
        if normalise(line) == "start over" {
            self.helped = None;
            self.reset_topics();
            return Ok(Some(Reply { text: self.wording("crisis_over", &[]), facts: Vec::new(), intent: Intent::Crisis, tier: Tier::Crisis }));
        }
        if let Some(l) = named(line) {
            self.place = Place { line: Some(l), basis: Basis::Told, may_look_up: false };
        }
        Ok(Some(self.crisis_reply("crisis_again")))
    }

    /// Whether an earlier part of this conversation was a crisis that isn't over.
    pub(crate) fn crisis_before(&mut self, before: &[String]) {
        self.abuse_before(before);
        self.crisis = before.iter().fold(None, |now, line| match self.suicide_in(line) {
            Some(who) => Some(who),
            None if normalise(line) == "start over" => None,
            None => now,
        });
    }

    /// The country from the IP address has come in (`None`: it could not be found). Returns what
    /// to add to a crisis reply already given: the right line when the guess was wrong, or where
    /// to find help elsewhere when it can't be confirmed.
    pub fn located(&mut self, code: Option<&str>) -> Option<String> {
        if self.place.basis == Basis::Told {
            return None;
        }
        let guess = self.place.line;
        let Some(code) = code else {
            self.place.basis = Basis::Guess;
            return self.crisis.and(guess).map(|_| self.wording("crisis_elsewhere", &[]));
        };
        self.country = Some(code.to_string());
        self.place.line = of_country(code);
        let agrees = guess.is_none() || guess == self.place.line;
        self.place.basis = if agrees { Basis::Found } else { Basis::Disputed };
        self.crisis?;
        (guess != self.place.line).then(|| format!("{} {}", self.wording("crisis_correct", &[]), self.crisis_line()))
    }

    /// The line for the country, and while that is uncertain, where to find others.
    fn crisis_line(&self) -> String {
        let Some(l) = self.place.line else { return self.wording("crisis_anywhere", &[]) };
        let line = self.wording("crisis_line", &[("country", l.country), ("what", l.what), ("emergency", l.emergency)]);
        if self.place.uncertain() { format!("{line} {}", self.wording("crisis_elsewhere", &[])) } else { line }
    }

    pub(crate) fn wording(&self, name: &str, vars: &[(&str, &str)]) -> String {
        if self.templates.has(name) {
            return self.templates.say(name, vars);
        }
        Templates::parse(WORDINGS).expect("the built-in wordings are tested").say(name, vars)
    }

    fn crisis_reply(&mut self, opening: &str) -> Reply {
        self.last = Credit::NoFacts;
        let line = self.crisis_line();
        let end = self.wording(if opening == "crisis_again" { "crisis_mistake" } else { "crisis_private" }, &[]);
        let text = format!("{} {line} {end}", self.wording(opening, &[]));
        Reply { text, facts: Vec::new(), intent: Intent::Crisis, tier: Tier::Crisis }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_line_is_complete_and_every_zone_has_one() {
        assert!(rows(LINES).all(|r| r.len() == 8 && r.iter().all(|f| !f.is_empty()) && r[6].starts_with("https://")));
        assert!(rows(ZONES).all(|r| lines().any(|l| l.code == r[1])));
    }

    #[test]
    fn the_wordings_are_built_in() {
        let t = Templates::parse(WORDINGS).unwrap();
        assert!(["crisis_self", "crisis_other", "crisis_again", "crisis_line", "crisis_anywhere", "crisis_over", "crisis_private", "crisis_mistake", "crisis_correct", "crisis_elsewhere"].iter().all(|n| t.has(n)));
    }

    #[test]
    fn finds_the_country() {
        assert_eq!(of_zone("America/New_York").unwrap().code, "US");
        assert_eq!(of_zone("America/Toronto").unwrap().code, "CA");
        assert_eq!(of_zone("Europe/London").unwrap().code, "GB");
        assert!(of_zone("UTC").is_none() && of_zone("Europe/Paris").is_none());
        assert_eq!(of_country("nz").unwrap().code, "NZ");
        assert_eq!(named("I'm in Northern Ireland").unwrap().code, "GB");
        assert_eq!(named("the US").unwrap().code, "US");
        assert!(named("nobody likes us here").is_none() && named("France").is_none());
        assert!(here(Some("France")).line.is_none());
    }
}
