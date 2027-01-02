//! "Report this" in a chat: saves the last messages and how the last reply came about, only when
//! asked (see the `reports` crate). The messages come from the history the chat app sends, or in
//! `peeso-cli chat` from this session's memory.

use std::collections::VecDeque;
use std::hash::{BuildHasher, RandomState};
use std::io;
use std::path::{Path, PathBuf};

use answer::{Answerer, Intent, Trace, templates};
use reports::{LAST, Message, Report, Store};
use understand::calendar::Moment;
use understand::report::{self, Command};
use understand::talk::yes_no;
use understand::text::normalise;

use super::cite::Cite;
use super::opts::Opts;

/// Replies whose making is remembered, until the process ends or the account is closed.
const TRACES: usize = 40;

pub struct Reporting {
    store: Store,
    audit: PathBuf,
    account: String,
    settings: Vec<String>,
    days: u32,
    traces: VecDeque<(u64, Option<Trace>, u128)>,
    mark: RandomState,
}

/// Where the reports of the person with this memory are.
pub fn folder(personal: &Path) -> PathBuf {
    personal.with_file_name("reports")
}

/// Notes in a personal audit log that a report was made or deleted, never what is in it.
pub fn log(personal: &Path, action: &str, id: &str) -> io::Result<()> {
    fairness::review::audit(&understand::store::beside(personal, ".audit.log"), &Moment::now().date.to_string(), action, &format!("report {id}"))
}

/// Deletes the reports next to `personal` that are too old, unless a backup is being made.
pub fn prune(personal: &Path, days: u32) -> io::Result<()> {
    let _leave = match maintenance::writing() {
        Err(e) if maintenance::is_paused(&e) => return Ok(()),
        leave => leave?,
    };
    for id in Store::new(folder(personal)).prune(Moment::now().date, days)? {
        log(personal, "report-expired", &id)?;
    }
    Ok(())
}

fn settings(o: &Opts, cite: Cite) -> Vec<String> {
    let on = |b: bool| if b { "on" } else { "off" };
    vec![
        format!("search {:?}", o.search).to_lowercase(),
        format!("think {}", on(o.think)),
        format!("source line {}", cite.name()),
        format!("conversational engine {}", on(o.conv.on)),
        format!("fairness check {}", on(o.fairness.is_some())),
        format!("word senses {}", on(o.senses)),
        format!("inheritance {}", on(o.inherit)),
        format!("cut-offs: plain {}, ratio {}, seed match {}, recall {}", o.cfg.plain, o.cfg.ratio, o.cfg.seed_match, o.cfg.recall),
    ]
}

/// Whether a line of the person belongs to reporting, not to the conversation: the command, or
/// the answer to what a report asked (`replied`: the reply before it). Never one that shows a
/// crisis, whatever else it says.
fn is_ours(a: &Answerer, replied: &str, line: &str) -> bool {
    (report::read(line).is_some() || asked(a, replied).is_some() && yes_no(&a.tidy(line)).is_some()) && a.crisis_in(line).is_none()
}

enum Question {
    Fill,
    Delete,
}

/// What the last reply asked about a report.
fn asked(a: &Answerer, replied: &str) -> Option<Question> {
    let ends = |name: &str| replied.trim_end().ends_with(&a.templates.say(name, &[]));
    if ends("report_ask") { Some(Question::Fill) } else { ends("report_delete_ask").then_some(Question::Delete) }
}

/// The chat without the lines about reports and the replies to them.
pub fn apart(a: &Answerer, chat: &[Message]) -> Vec<Message> {
    let (mut out, mut ours, mut replied) = (Vec::new(), false, "");
    for m in chat {
        if !m.peeso {
            ours = is_ours(a, replied, &m.text);
        } else {
            replied = &m.text;
        }
        if !ours {
            out.push(m.clone());
        }
    }
    out
}

impl Reporting {
    pub fn new(o: &Opts, cite: Cite, account: &str) -> Self {
        Self { store: Store::new(folder(&o.personal)), audit: o.personal.clone(), account: account.to_string(), settings: settings(o, cite), days: o.report_days, traces: VecDeque::new(), mark: RandomState::new() }
    }

    fn key(&self, line: &str, reply: &str) -> u64 {
        self.mark.hash_one((normalise(line), normalise(reply)))
    }

    /// Remembers how `reply` to `line` came about.
    pub fn keep(&mut self, line: &str, reply: &str, trace: Option<Trace>, ms: u128) {
        self.traces.push_front((self.key(line, reply), trace, ms));
        self.traces.truncate(TRACES);
    }

    /// Nothing said so far is remembered here (after a crisis).
    pub fn drop_traces(&mut self) {
        self.traces.clear();
    }

    /// The reply to `line` when it is about reports. `chat`: every message before it.
    pub fn turn(&mut self, a: &mut Answerer, chat: &[Message], line: &str) -> io::Result<Option<String>> {
        // The helpline comes before any command, and nothing of such a line is saved.
        if a.crisis_in(line).is_some() {
            return Ok(None);
        }
        let replied = chat.last().filter(|m| m.peeso).map_or("", |m| &m.text);
        if let (Some(q), Some(yes)) = (asked(a, replied), yes_no(&a.tidy(line))) {
            let text = self.answered(a, chat, &q, yes, replied);
            return super::unless_paused(a, text).map(Some);
        }
        let Some(command) = report::read(line) else { return Ok(None) };
        let text = match command {
            Command::Make { whole, note } => self.make(a, chat, whole, note),
            Command::List => self.list(a),
            Command::Show(id) => self.store.read(&id).map(|r| r.unwrap_or_else(|| a.templates.say("report_unknown", &[("id", &id)]))),
            Command::Delete(id) => self.delete(a, &id),
        };
        super::unless_paused(a, text).map(Some)
    }

    fn report(&self, a: &mut Answerer, chat: &[Message], whole: bool, note: String) -> Option<Report> {
        let mut said = apart(a, chat);
        // A line without a reply is not the one being reported.
        while said.last().is_some_and(|m| !m.peeso) {
            said.pop();
        }
        let (last, before) = said.split_last()?;
        let line = before.iter().rfind(|m| !m.peeso).map_or("", |m| &m.text);
        let key = self.key(line, &last.text);
        let found = self.traces.iter().find(|t| t.0 == key);
        let detail = found.map(|(_, trace, ms)| {
            let mut lines = trace.as_ref().map_or_else(|| vec!["No question was looked up for this reply: it answered an offer, or is a fixed one.".to_string()], |t| a.explain(t));
            lines.push(format!("Took: {ms} ms"));
            lines
        });
        let from = if whole { 0 } else { said.len().saturating_sub(LAST) };
        let messages = said.split_off(from);
        Some(Report { made: Moment::now(), account: self.account.clone(), version: env!("CARGO_PKG_VERSION").into(), note, whole, messages: Some(messages), sources: a.loaded(), settings: self.settings.clone(), detail })
    }

    fn make(&mut self, a: &mut Answerer, chat: &[Message], whole: bool, note: String) -> io::Result<String> {
        let Some(mut r) = self.report(a, chat, whole, note) else { return Ok(a.templates.say("report_none", &[])) };
        // A report and its line in the audit log, or neither.
        let _leave = maintenance::writing()?;
        prune(&self.audit, self.days)?;
        let kept = r.messages.as_ref().map_or(0, Vec::len);
        let said = apart(a, chat);
        let first = said.iter().rposition(|m| m.peeso).map_or(0, |i| i + 1).saturating_sub(kept);
        // In a crisis from the message that showed it until "start over".
        let (mut crisis, mut touched) = (false, false);
        for (i, m) in said.iter().enumerate() {
            if !m.peeso {
                crisis = a.crisis_in(&m.text).is_some() || crisis && normalise(&m.text) != "start over";
            }
            touched |= crisis && i >= first;
        }
        if touched {
            r.messages = None;
            let id = self.store.save(&r)?;
            log(&self.audit, "report-made", &id)?;
            return Ok(format!("{} {}", a.templates.say("report_bare", &[("id", &id)]), a.templates.say("report_ask", &[])));
        }
        let id = self.store.save(&r)?;
        log(&self.audit, "report-made", &id)?;
        Ok(a.templates.say("report_saved", &[("id", &id), ("what", &what(whole, kept))]))
    }

    /// The answer to what the last reply asked.
    fn answered(&mut self, a: &mut Answerer, chat: &[Message], q: &Question, yes: bool, replied: &str) -> io::Result<String> {
        if !yes {
            return Ok(a.templates.say("report_kept", &[]));
        }
        let mine = self.store.list()?;
        let ids: Vec<String> = replied.split(|c: char| !c.is_alphanumeric()).filter(|w| mine.iter().any(|e| e.id == *w)).map(str::to_string).collect();
        if ids.is_empty() {
            return Ok(a.templates.say("report_empty", &[]));
        }
        if let Question::Delete = q {
            let _leave = maintenance::writing()?;
            let done = ids.iter().map(|id| self.delete(a, id)).collect::<io::Result<Vec<_>>>()?;
            return Ok(done.join(" "));
        }
        let entry = mine.iter().find(|e| e.id == ids[0]).expect("found above");
        // What the command that made it asked for.
        let whole = chat.iter().rev().filter(|m| !m.peeso).find_map(|m| report::read(&m.text)).is_some_and(|c| matches!(c, Command::Make { whole: true, .. }));
        let Some(r) = self.report(a, chat, whole, entry.note.clone()) else { return Ok(a.templates.say("report_none", &[])) };
        self.store.put(&r, &entry.id)?;
        Ok(a.templates.say("report_filled", &[("id", &entry.id), ("what", &what(whole, r.messages.map_or(0, |m| m.len())))]))
    }

    fn list(&self, a: &Answerer) -> io::Result<String> {
        prune(&self.audit, self.days)?;
        let all = self.store.list()?;
        let one = |e: &reports::Entry| format!("{} from {}{}", e.id, e.date.long(), if e.note.is_empty() { String::new() } else { format!(" (\"{}\")", e.note) });
        let list: Vec<String> = all.iter().map(one).collect();
        let n = if all.len() == 1 { "1 report".to_string() } else { format!("{} reports", all.len()) };
        Ok(if all.is_empty() { a.templates.say("report_empty", &[]) } else { a.templates.say("report_list", &[("n", &n), ("list", &templates::join(&list))]) })
    }

    fn delete(&self, a: &Answerer, id: &str) -> io::Result<String> {
        let _leave = maintenance::writing()?;
        if !self.store.delete(id)? {
            return Ok(a.templates.say("report_unknown", &[("id", id)]));
        }
        log(&self.audit, "report-deleted", id)?;
        Ok(a.templates.say("report_deleted", &[("id", id)]))
    }

    /// The fact a "forget that …" is about, before it is forgotten.
    pub fn forgets(a: &Answerer, line: &str) -> Vec<String> {
        let Intent::Forget(what) = answer::classify(line) else { return Vec::new() };
        // Then nothing is forgotten: the reply is the helpline.
        if a.in_crisis() || a.crisis_in(line).is_some() {
            return Vec::new();
        }
        let record = a.personal.best(&what).filter(|h| h.1 >= a.cfg.recall).map(|h| h.0.sentence.clone());
        record.into_iter().chain([what]).collect()
    }

    /// What to add after forgetting `facts`, when a report still holds one of them.
    pub fn still_held(&self, a: &Answerer, facts: &[String]) -> io::Result<Option<String>> {
        // Nothing was forgotten while a backup is made.
        if maintenance::paused() {
            return Ok(None);
        }
        let ids = self.store.holding(&facts.iter().map(String::as_str).collect::<Vec<_>>())?;
        let Some(first) = ids.first() else { return Ok(None) };
        let (name, list) = if ids.len() == 1 { ("report_holds", first.clone()) } else { ("reports_hold", templates::join(&ids)) };
        Ok(Some(format!("{} {}", a.templates.say(name, &[("id", &list)]), a.templates.say("report_delete_ask", &[]))))
    }
}

/// "The last 10 messages".
fn what(whole: bool, n: usize) -> String {
    let s = if n == 1 { "message" } else { "messages" };
    if whole { format!("the whole chat ({n} {s})") } else { format!("the last {n} {s}") }
}
