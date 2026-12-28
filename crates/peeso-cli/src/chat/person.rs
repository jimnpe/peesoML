//! One account of `serve --api`: its answerer, and how far its current conversation has got.

use std::collections::HashSet;
use fs_err as fs;
use std::hash::{BuildHasher, RandomState};
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

use answer::Answerer;
use answer::crisis::Place;
use api::{Answer, Asked};
use reports::Message;
use content::Allowance;
use understand::store::beside;

use super::converse::Gate;
use super::offers::Offers;
use super::opts::Opts;
use super::place::Lookup;
use super::reporting::{self, Reporting};
use super::{log_merges, open, shown};

/// The same request again within this time is a retry: it gets the same reply, and is not
/// carried out twice.
const RETRY: Duration = Duration::from_secs(60);
/// A client may leave out the start of a long conversation. This many messages in a row are
/// enough to know it by (`answer` looks back five questions).
const KNOWN_BY: usize = 5;
/// Files a command may change while the server runs (`memory delete`, `alias`, `setup`).
const FILES: [&str; 6] = ["", ".records", ".flags", ".aliases", ".never-say", ".settings"];

type Stamp = Vec<Option<(SystemTime, u64)>>;

/// "ConceptNet 5.7 (Verbosity; CC BY 4.0)" → "ConceptNet 5.7": a credit without its details, which
/// the field `sources` has in full.
fn short(credit: &str) -> &str {
    credit.split(" (").next().unwrap_or(credit).trim()
}

/// The line that names where a fact comes from, unless the text says so already.
fn source_line(text: &str, sources: &[String]) -> Option<String> {
    let mut names: Vec<&str> = sources.iter().map(|s| short(s)).filter(|s| !s.is_empty()).collect();
    let mut seen = HashSet::new();
    names.retain(|n| seen.insert(*n));
    if names.is_empty() || names.iter().any(|n| text.contains(n)) {
        return None;
    }
    Some(format!("{}: {}", if names.len() == 1 { "Source" } else { "Sources" }, names.join(", ")))
}

fn text_of_pause(a: &Answerer, text: &str) -> bool {
    ["paused", "paused_search"].iter().any(|t| text.contains(&a.templates.say(t, &[])))
}

pub struct Person {
    o: Opts,
    a: Answerer,
    overlay: PathBuf,
    offers: Offers,
    gate: Gate,
    lookup: Lookup,
    reports: Reporting,
    allow: Allowance,
    /// Whether a fact's reply ends in its source (`serve --source-line`).
    cite: bool,
    /// Where they are, as far as known when a conversation starts.
    place: Place,
    files: Stamp,
    /// The fingerprints of what they said in this conversation. Only this process can make them.
    said: Vec<u64>,
    mark: RandomState,
    last: Option<(Instant, Answer)>,
    merges: HashSet<String>,
}

fn stamp(o: &Opts) -> Stamp {
    let reviewed = o.fairness.iter().map(|f| f.reviewed.clone());
    let of = |p: PathBuf| fs::metadata(p).ok().and_then(|m| Some((m.modified().ok()?, m.len())));
    FILES.iter().map(|s| beside(&o.personal, s)).chain(reviewed).map(of).collect()
}

fn offers(o: &Opts, overlay: &Path) -> Offers {
    Offers::new(&o.personal, overlay.to_path_buf(), o.search, o.missed, o.think).quietly()
}

impl Person {
    pub fn open(base: &Opts, users: &Path, account: &str, allow: Allowance, cite: bool) -> io::Result<Self> {
        let dir = users.join(account);
        fs::create_dir_all(&dir)?;
        let mut o = base.clone().for_person(&dir.join("personal.hdc"));
        o.sources.online = vec![dir.join("online.hdc")];
        o.conv.account = Some(account.to_string());
        let files = stamp(&o);
        let (mut a, overlay) = open(&o)?;
        a.place.may_look_up = o.crisis_lookup && o.country.is_none();
        let mut lookup = Lookup::new(&o.personal);
        if o.locate && o.country.is_none() {
            lookup.daily();
        }
        let reports = Reporting::new(&o, cite, account);
        reporting::prune(&o.personal, o.report_days)?;
        let gate = Gate::open(&o.conv, dir.join("converse-rejections.log"))?;
        Ok(Self { place: a.place, offers: offers(&o, &overlay), a, overlay, gate, lookup, reports, allow, cite, files, said: Vec::new(), mark: RandomState::new(), last: None, merges: HashSet::new(), o })
    }

    /// Whether the content settings or the files were changed since the last answer.
    pub fn outdated(&self, allow: Allowance) -> bool {
        self.allow != allow || self.files != stamp(&self.o)
    }

    pub fn answer(&mut self, asked: &Asked) -> io::Result<Answer> {
        let before: Vec<u64> = asked.chat.iter().filter(|m| !m.peeso).map(|m| self.mark.hash_one(&m.text)).collect();
        let line = self.mark.hash_one(&asked.line);
        if let Some((at, answer)) = &self.last
            && at.elapsed() < RETRY
            && self.said.split_last() == Some((&line, &before))
        {
            return Ok(answer.clone());
        }
        let goes_on = !before.is_empty() && (before == self.said || before.len() >= KNOWN_BY && self.said.ends_with(&before));
        let chat: Vec<Message> = asked.chat.iter().map(|m| Message { peeso: m.peeso, text: m.text.clone() }).collect();
        let (mut parts, mut took) = (Vec::new(), None);
        if !goes_on {
            // What was said about reports is no part of the conversation.
            let talk = reporting::apart(&self.a, &chat);
            let earlier: Vec<String> = talk.iter().filter(|m| !m.peeso).map(|m| m.text.clone()).collect();
            let replied = talk.iter().rfind(|m| m.peeso).map_or("", |m| &m.text);
            self.a.new_conversation(&earlier, replied)?;
            self.a.place = self.place;
            self.offers = offers(&self.o, &self.overlay);
            self.last = None;
            self.said = before;
            // Nothing comes before the helpline: what it thought about waits for another chat.
            if chat.is_empty() && self.a.crisis_in(&asked.line).is_none() {
                parts = self.offers.report(&mut self.a)?.into_iter().map(|l| self.a.net.guard(l)).collect();
            }
            if let Some(question) = earlier.last() {
                self.offers.stands(&mut self.a, replied, question, &asked.line, &mut self.gate)?;
            }
        }
        parts.extend(self.found().flatten());
        if let Some(text) = self.reports.turn(&mut self.a, &chat, &asked.line)? {
            self.offers.sources.clear();
            self.offers.uncredited = false;
            parts.push(self.a.net.guard(text));
        } else {
            let (forgets, start) = (Reporting::forgets(&self.a, &asked.line), Instant::now());
            self.a.take_trace();
            parts.push(shown(&mut self.a, &mut self.offers, &mut self.gate, &asked.line)?);
            took = Some(start.elapsed().as_millis());
            parts.extend(self.reports.still_held(&self.a, &forgets)?);
        }
        if self.cite && self.offers.uncredited {
            parts.extend(source_line(&parts[parts.len() - 1], &self.offers.sources).map(|l| self.a.net.guard(l)));
        }
        log_merges(&self.a, &mut self.merges, &self.o.personal.with_file_name("sense-merges.log"))?;
        self.offers.settle()?;
        self.files = stamp(&self.o);
        self.said.push(line);
        let more = self.a.place.wants_lookup();
        let text = parts.join("\n\n");
        if self.a.crisis_in(&asked.line).is_some() {
            self.reports.drop_traces();
        } else if let Some(ms) = took {
            let trace = self.a.take_trace();
            self.reports.keep(&asked.line, &text, trace, ms);
        }
        if more {
            self.lookup.now();
        }
        let answer = Answer { text, sources: self.offers.sources.clone(), more };
        // A retry finds what is still being looked up in the next reply. What a backup kept back is
        // tried again.
        let refused = text_of_pause(&self.a, &answer.text);
        self.last = (!refused).then(|| (Instant::now(), Answer { more: false, ..answer.clone() }));
        Ok(answer)
    }

    /// The country, once it is found: what it adds to a reply already given, if anything.
    pub fn found(&mut self) -> Option<Option<String>> {
        let code = self.lookup.found(Duration::ZERO)?;
        Some(self.a.located(code.as_deref()).map(|t| self.a.net.guard(t)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_source_is_named_shortly_and_once() {
        let of = |text: &str, s: &[&str]| source_line(text, &s.iter().map(ToString::to_string).collect::<Vec<_>>());
        assert_eq!(of("x", &["Wikidata (CC0 1.0): Q90 P131", "Wikidata (CC0 1.0): Q90 P17"]).as_deref(), Some("Source: Wikidata"));
        assert_eq!(of("x", &["ConceptNet 5.7 (Verbosity; CC BY 4.0)", "a pack v1 (AGPL-3.0 (part of it)) [line 2]"]).as_deref(), Some("Sources: ConceptNet 5.7, a pack v1"));
        assert_eq!(of("Wikidata says x", &["Wikidata (CC0 1.0)"]), None);
        assert_eq!(of("x", &[]), None);
    }
}
