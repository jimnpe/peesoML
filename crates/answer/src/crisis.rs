//! What peesoML says to someone who may be thinking of suicide (`understand::crisis` finds it):
//! the crisis line of the country they are in, and the emergency number.
//!
//! - It comes before every other step. The message is not remembered, logged as missed, queued,
//!   or searched for online, and it causes no network use: the numbers are built in, and the
//!   country was found out before.
//! - The country is the one that was set (`--country`, `PEESO_COUNTRY`), else the one `chat
//!   --locate` found from the IP address, else the one the machine's time zone belongs to. The reply names it, so a wrong guess shows, and the next
//!   message can name another one.
//! - For a country not in the list it gives the emergency services and an international
//!   directory, never another country's number.
//! - The conversation is dropped: recent questions and topics, what it was told to remember in
//!   this session, and (in `chat`) what the session logged as missed or queued.
//! - Every later message in the session gets the line again, kindly, and nothing else, until the
//!   user says "start over" (it may have misunderstood) or opens a new chat.

use std::io;

use understand::crisis::Who;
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
    rows(LINES).map(|r| Line { code: r[0], country: r[1], names: r[2], what: r[3], emergency: r[4] })
}

/// The line for a country code or name ("US", "canada").
pub fn of_country(name: &str) -> Option<Line> {
    let n = normalise(name);
    lines().find(|l| l.code.eq_ignore_ascii_case(&n) || l.names.split(',').any(|x| x == n))
}

/// The country a short message names. "us" is a word too, so codes don't count here.
fn named(line: &str) -> Option<Line> {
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
    let link = std::fs::read_link("/etc/localtime").ok()?;
    link.to_str()?.split_once("zoneinfo/").map(|(_, z)| z.to_string())
}

/// The line for where this machine is. A country that was set but isn't in the list gets none:
/// the time zone must not overrule it.
pub fn here(set: Option<&str>) -> Place {
    let line = match set {
        Some(c) => of_country(c),
        None => zone().and_then(|z| of_zone(&z)),
    };
    Place { line, named: false }
}

/// Whose line a crisis reply gives.
#[derive(Clone, Copy, Debug, Default)]
pub struct Place {
    pub line: Option<Line>,
    /// The user named the country, so nothing found out later replaces it.
    named: bool,
}

impl Place {
    /// The country a code or name stands for; one without a line leaves none, so that its
    /// people get the directory and not another country's number.
    pub fn set(&mut self, country: &str) {
        if !self.named {
            self.line = of_country(country);
        }
    }
}

impl Answerer {
    /// The reply when `line` is, or follows, a message from someone in crisis.
    pub(crate) fn crisis_first(&mut self, line: &str) -> io::Result<Option<Reply>> {
        if let Some(who) = understand::crisis::read(line) {
            self.reset_topics();
            for id in self.personal.session.clone() {
                self.personal.delete(id, "drop-conversation")?;
            }
            self.crisis = Some(who);
            return Ok(Some(self.crisis_reply(if who == Who::Me { "crisis_self" } else { "crisis_other" })));
        }
        if self.crisis.is_none() {
            return Ok(None);
        }
        if normalise(line) == "start over" {
            self.reset_topics();
            return Ok(Some(Reply { text: self.wording("crisis_over", &[]), facts: Vec::new(), intent: Intent::Crisis, tier: Tier::Crisis }));
        }
        if let Some(l) = named(line) {
            self.place = Place { line: Some(l), named: true };
        }
        Ok(Some(self.crisis_reply("crisis_again")))
    }

    fn wording(&self, name: &str, vars: &[(&str, &str)]) -> String {
        if self.templates.has(name) {
            return self.templates.say(name, vars);
        }
        Templates::parse(WORDINGS).expect("the built-in wordings are tested").say(name, vars)
    }

    fn crisis_reply(&mut self, opening: &str) -> Reply {
        self.last = Credit::NoFacts;
        let line = match self.place.line {
            Some(l) => self.wording("crisis_line", &[("country", l.country), ("what", l.what), ("emergency", l.emergency)]),
            None => self.wording("crisis_anywhere", &[]),
        };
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
        assert!(rows(LINES).all(|r| r.len() == 7 && r.iter().all(|f| !f.is_empty()) && r[5].starts_with("https://")));
        assert!(rows(ZONES).all(|r| lines().any(|l| l.code == r[1])));
    }

    #[test]
    fn the_wordings_are_built_in() {
        let t = Templates::parse(WORDINGS).unwrap();
        assert!(["crisis_self", "crisis_other", "crisis_again", "crisis_line", "crisis_anywhere", "crisis_over", "crisis_private", "crisis_mistake"].iter().all(|n| t.has(n)));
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

    #[test]
    fn a_country_the_user_named_stays() {
        let mut p = Place { line: of_country("CA"), named: false };
        p.set("IE");
        assert_eq!(p.line.unwrap().code, "IE");
        p.set("FR");
        assert!(p.line.is_none());
        p = Place { line: of_country("NZ"), named: true };
        p.set("US");
        assert_eq!(p.line.unwrap().code, "NZ");
    }
}
