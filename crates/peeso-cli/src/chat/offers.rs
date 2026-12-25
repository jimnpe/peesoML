//! What `chat` does with a question it can't answer: it is kept in the missed-questions log,
//! looked up online if the user says yes (`--search`) or always wants that (`--search-always`),
//! or queued to think about (`--think`). Nothing is searched without one of the two, and "I'll
//! think about that tonight" is said only once the question is in the queue.

use std::io;
use std::path::{Path, PathBuf};

use answer::{Answerer, Intent, Reply, Tier, question_of};
use maintenance::Kind;
use understand::calendar::{Date, Moment};
use understand::missed::Log;
use understand::Act;
use understand::store::clean;
use understand::talk::{self, yes_no};
use understand::text::normalise;
use understand::thoughts::{Queue, Status};

use super::web::Web;

/// When `chat` may search.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Search {
    #[default]
    Off,
    Ask,
    Always,
}

pub struct Offers {
    personal: PathBuf,
    search: Search,
    web: Option<Web>,
    missed: bool,
    think: bool,
    /// The question it offered to research, for the next message only.
    offered: Option<(String, Reply)>,
    /// What this session put in the log and the queue, so it can be taken back.
    noted: Vec<String>,
    queued: Vec<String>,
    /// The miss of this turn, not yet in the log: the question and what it was taken for.
    late: Option<(String, String)>,
    /// Where the last reply comes from, by name.
    pub sources: Vec<String>,
    /// The last reply states a fact from those sources, and doesn't name them itself.
    pub uncredited: bool,
}

fn today() -> String {
    Moment::now().date.to_string()
}

/// The question as asked, or in its plain wording when it only made sense at that moment ("what
/// is it used for?").
fn full(asked: &str, reply: &Reply) -> String {
    let alone = |x: &str| normalise(asked).contains(x);
    question_of(&reply.intent).filter(|q| !alone(&q.x)).map_or_else(|| asked.to_string(), |q| q.plain())
}

/// The question type the rules took a line for, in one word.
fn guess(reply: &Reply) -> String {
    question_of(&reply.intent).map_or_else(|| "unknown".into(), |q| format!("{:?}", q.kind).to_lowercase())
}

impl Offers {
    pub fn new(personal: &Path, overlay: PathBuf, search: Search, missed: bool, think: bool) -> Self {
        Self { personal: personal.to_path_buf(), search, web: (search != Search::Off).then(|| Web::new(overlay)), missed, think, offered: None, noted: Vec::new(), queued: Vec::new(), late: None, sources: Vec::new(), uncredited: false }
    }

    /// Says nothing about a search on the screen, for a server whose output is a log.
    pub fn quietly(mut self) -> Self {
        if let Some(w) = &mut self.web {
            w.quiet = true;
        }
        self
    }

    /// The reply to `line`, with what is offered or promised when there is no answer.
    pub fn turn(&mut self, a: &mut Answerer, line: &str, gate: &mut super::converse::Gate) -> io::Result<String> {
        let tidy = a.tidy(line);
        if [line, &tidy].iter().any(|l| understand::crisis::read(l).is_some()) {
            // Whatever happens to the files, the reply to this one comes.
            if let Err(e) = self.drop_session() {
                eprintln!("(what this chat had noted could not be deleted: {e})");
            }
        }
        self.sources.clear();
        self.uncredited = false;
        if let Some((question, reply)) = self.offered.take() {
            match yes_no(&tidy) {
                Some(true) if maintenance::paused() => {
                    self.offered = Some((question, reply));
                    return Ok(a.templates.say("paused_search", &[]));
                }
                Some(true) => return self.look_up(a, &question, &reply),
                Some(false) => return Ok(a.templates.say("declined", &[])),
                None if talk::read(&tidy) == Some(Act::Unsure) => {
                    self.offered = Some((question, reply));
                    return Ok(a.templates.say("offer_open", &[]));
                }
                None => {}
            }
        }
        let reply = a.answer(line)?;
        if !matches!(reply.intent, Intent::Talk(_) | Intent::Wrong(_)) {
            self.sources = a.sources();
            self.uncredited = a.is_sourced() && matches!(reply.tier, Tier::Plain | Tier::Inherited) && reply.intent != Intent::Credit;
        }
        // A line that asked nothing is no missed question.
        let asked = reply.intent != Intent::Unclear(String::new());
        if self.missed && asked && matches!(reply.tier, Tier::DontKnow | Tier::Asked) {
            self.late = Some((line.to_string(), guess(&reply)));
        }
        // "What is my tax rate?" is no question for a web page, but one to think about.
        let own = a.subject(&tidy, &reply).is_none();
        if reply.tier != Tier::DontKnow || own && question_of(&reply.intent).is_none() {
            // The conversational engine, when on, phrases it; otherwise chat's own sentence.
            return gate.say(a, &reply);
        }
        let question = full(&tidy, &reply);
        match if own || maintenance::paused() { Search::Off } else { self.search } {
            Search::Always => self.look_up(a, &question, &reply),
            Search::Ask => {
                // "Not that I know of …" says more than that it doesn't know.
                let bare = reply.text == a.templates.say("unknown", &[]);
                let text = if bare { a.templates.say("offer_search", &[]) } else { format!("{} {}", reply.text, a.templates.say("offer_search_too", &[])) };
                self.offered = Some((question, reply));
                Ok(text)
            }
            Search::Off => self.promise(a, &question, reply.text.clone(), false),
        }
    }

    /// Whether `text`, a reply of this conversation from before a restart, made an offer that
    /// `line` answers. Then the offer stands again, for `question`.
    pub fn stands(&mut self, a: &mut Answerer, text: &str, question: &str, line: &str, gate: &mut super::converse::Gate) -> io::Result<()> {
        if self.search == Search::Ask && text.contains(&a.templates.say("offer_search_too", &[])) && yes_no(&a.tidy(line)).is_some() {
            self.turn(a, question, gate)?;
            self.late = None;
        }
        Ok(())
    }

    /// Writes this turn's miss to the log. Called once the reply is on the screen, so nobody
    /// waits for the disk. During a backup it is held, and written after it.
    pub fn settle(&mut self) -> io::Result<()> {
        crate::maintenance_cmd::settle();
        if let Some((question, guess)) = self.late.take() {
            if let Err(e) = Log::open(&self.personal)?.add(&question, &guess, &today()) {
                if !maintenance::is_paused(&e) {
                    return Err(e);
                }
                maintenance::hold(Kind::Missed, &self.personal, &[today(), guess, clean(&question)].join("\t"))?;
            }
            self.noted.push(question);
        }
        Ok(())
    }

    /// After a message from someone in crisis, nothing of the conversation is kept: what this
    /// session logged and queued goes (the answerer drops what it was told).
    fn drop_session(&mut self) -> io::Result<()> {
        self.offered = None;
        if self.noted.is_empty() && self.queued.is_empty() {
            return Ok(());
        }
        maintenance::end_early()?;
        crate::maintenance_cmd::settle();
        if !self.noted.is_empty() {
            let mut log = Log::open(&self.personal)?;
            for q in self.noted.drain(..) {
                log.undo(&q)?;
            }
        }
        let mut queue = Queue::open(&self.personal)?;
        for id in self.queued.drain(..).filter_map(|q| queue.find(&q)).collect::<Vec<_>>() {
            queue.delete(id)?;
        }
        Ok(())
    }

    fn look_up(&mut self, a: &mut Answerer, question: &str, reply: &Reply) -> io::Result<String> {
        let web = self.web.as_mut().expect("offered only with search on");
        match web.answer(a, question, reply)? {
            Some(found) => {
                self.sources = a.sources();
                Ok(found)
            }
            None if self.search == Search::Always => self.promise(a, question, reply.text.clone(), true),
            None => {
                let text = a.templates.say(if self.web.as_ref().is_some_and(|w| w.unreached) { "search_failed" } else { "search_none" }, &[]);
                self.promise(a, question, text, true)
            }
        }
    }

    /// Adds "I'll think about that tonight." once the question is queued.
    fn promise(&mut self, a: &Answerer, question: &str, text: String, search: bool) -> io::Result<String> {
        if !self.think || maintenance::paused() {
            return Ok(text);
        }
        let mut queue = Queue::open(&self.personal)?;
        let new = queue.find(question).is_none();
        if queue.add(question, search, &today())? {
            if new {
                self.queued.push(question.to_string());
            }
            return Ok(format!("{text} {}", a.templates.say("think", &[])));
        }
        Ok(text)
    }

    /// What came of the questions queued in earlier sessions; each is reported once and leaves
    /// the queue. A question nobody has thought about yet is thought about now.
    pub fn report(&mut self, a: &mut Answerer) -> io::Result<Vec<String>> {
        // They wait until a backup is made.
        if !self.think || maintenance::paused() {
            return Ok(Vec::new());
        }
        think(a, &self.personal, self.web.as_mut())?;
        let _leave = maintenance::writing()?;
        let mut queue = Queue::open(&self.personal)?;
        let mut out = Vec::new();
        let mut none = Vec::new();
        for t in queue.items.clone() {
            if t.status == Status::Found {
                let day = Date::parse(&t.date).map_or(t.date.clone(), Date::long);
                out.push(a.templates.say("thought_found", &[("q", &t.question), ("date", &day), ("answer", &t.answer)]));
            } else {
                none.push(format!("\"{}\"", t.question));
            }
            queue.delete(t.id)?;
        }
        if !none.is_empty() {
            out.push(a.templates.say("thought_none", &[("list", &answer::templates::join(&none))]));
        }
        Ok(out)
    }
}

/// Thinks about every waiting question: asks it again of what is known now and, when the user
/// had agreed to a search for it and search is on, looks it up once more. Returns how many.
pub fn think(a: &mut Answerer, personal: &Path, mut web: Option<&mut Web>) -> io::Result<usize> {
    let mut queue = Queue::open(personal)?;
    let waiting: Vec<_> = queue.items.iter().filter(|t| t.status == Status::Waiting).cloned().collect();
    for t in &waiting {
        a.reset_topics();
        let reply = a.answer(&t.question)?;
        let found = match (&mut web, reply.tier) {
            (Some(w), Tier::DontKnow) if t.search => w.answer(a, &t.question, &reply)?,
            (_, Tier::DontKnow | Tier::Asked) => None,
            _ => Some(reply.text),
        };
        queue.finish(t.id, found.as_deref())?;
    }
    a.reset_topics();
    Ok(waiting.len())
}
