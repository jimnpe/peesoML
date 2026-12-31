//! What peesoML says to someone who tells of abuse, sexual violence or trafficking
//! (`understand::abuse` finds it): that it believes them, and who helps with that kind of thing.
//!
//! - A plain disclosure is answered before anything else, like a crisis: nothing of it is kept,
//!   logged or searched for, and what was told in the chat goes.
//! - One that may be read wrong is shown the help once, kindly.
//! - Neither closes the chat. After a plain one, later answers repeat the help in one short line
//!   until "start over". Thoughts of suicide still close it (see `crisis`), and their line comes first.

use understand::abuse::{Disclosure, Kind, read, this_to_me};
use understand::crisis::Who;
use understand::text::normalise;

use crate::crisis::{named, of_kind};
use crate::{Answerer, Credit, Intent, Reply, Tier};

fn word(kind: Kind) -> &'static str {
    match kind {
        Kind::Sex => "sex",
        Kind::Family => "family",
        Kind::Trafficking => "trafficking",
        Kind::Child => "child",
        Kind::Concern => "worried",
    }
}

impl Answerer {
    /// What `line` discloses, also after a question about the thing ("that is happening to me").
    pub(crate) fn abuse_in(&self, line: &str) -> Option<Disclosure> {
        let this = || self.history.last().and_then(|q| this_to_me(line, &q.x));
        read(line).or_else(|| read(&self.respelled(line))).or_else(this)
    }

    /// The help for each kind, without the country when it is not known.
    fn helps(&self, kinds: &[Kind]) -> Vec<String> {
        let Some(l) = self.place.line else { return Vec::new() };
        let mut out: Vec<String> = kinds.iter().filter_map(|k| of_kind(l.code, word(*k)).map(str::to_string)).collect();
        out.dedup();
        out
    }

    /// At most two lines of help, and the emergency number.
    pub(crate) fn abuse_lines(&self, kinds: &[Kind]) -> String {
        let help = |k: &Kind| self.wording(&format!("abuse_help_{}", word(*k)), &[]);
        let Some(l) = self.place.line else {
            return self.wording("abuse_anywhere", &[("help", &kinds.iter().map(help).collect::<Vec<_>>().join(" or "))]);
        };
        // Where no number could be checked, what to ask for at the emergency number.
        let mut lines: Vec<String> = kinds
            .iter()
            .map(|k| match of_kind(l.code, word(*k)) {
                Some(what) => self.wording("abuse_line", &[("country", l.country), ("what", what)]),
                None => self.wording("abuse_ask", &[("country", l.country), ("emergency", l.emergency), ("help", &help(k))]),
            })
            .collect();
        lines.dedup();
        lines.truncate(2);
        lines.push(self.wording("abuse_danger", &[("emergency", l.emergency)]));
        lines.join(" ")
    }

    fn abuse_reply(&mut self, opening: &str, kinds: &[Kind], end: &[&str]) -> Reply {
        self.last = Credit::NoFacts;
        let mut parts = vec![self.wording(opening, &[]), self.abuse_lines(kinds)];
        parts.extend(end.iter().map(|n| self.wording(n, &[])));
        Reply { text: parts.join(" "), facts: Vec::new(), intent: Intent::Crisis, tier: Tier::Crisis }
    }

    /// The reply to a disclosure, or to a country named after one.
    pub(crate) fn abuse_first(&mut self, line: &str) -> Option<Reply> {
        if normalise(line) == "start over" && self.helped.take().is_some() {
            self.reset_topics();
            return Some(Reply { text: self.wording("crisis_over", &[]), facts: Vec::new(), intent: Intent::Crisis, tier: Tier::Crisis });
        }
        if let (Some(helped), Some(country)) = (&self.helped, named(line)) {
            let kinds = helped.kinds.clone();
            self.place = crate::crisis::here(Some(country.code));
            return Some(self.abuse_reply("abuse_open", &kinds, &[]));
        }
        let d = self.abuse_in(line)?;
        // Shown once: a second line that may mean something is answered as it stands.
        if !d.clear && self.helped.is_some() {
            return None;
        }
        if d.clear {
            self.forget_for_safety();
        }
        let who = if d.who == Who::Me { "self" } else { "other" };
        let opening = if d.clear { format!("abuse_{who}") } else { format!("abuse_unsure_{who}") };
        let reply = self.abuse_reply(&opening, &d.kinds, &["crisis_private", "abuse_open"]);
        self.helped = Some(d);
        Some(reply)
    }

    /// After a plain disclosure, the help again in one line under an answer.
    pub(crate) fn help_again(&mut self, reply: &mut Reply) {
        let Some(d) = self.helped.as_ref().filter(|d| d.clear) else { return };
        let what = self.helps(&d.kinds).into_iter().next().or_else(|| self.place.line.map(|l| format!("call {}", l.emergency)));
        if let Some(what) = what {
            reply.text = format!("{} {}", reply.text, self.wording("abuse_again", &[("what", &what)]));
        }
    }

    /// Help that was shown earlier in this conversation still stands.
    pub(crate) fn abuse_before(&mut self, before: &[String]) {
        self.helped = before.iter().fold(None, |now, line| match self.abuse_in(line) {
            Some(d) if d.clear || now.is_none() => Some(d),
            _ if normalise(line) == "start over" => None,
            _ => now,
        });
    }
}
