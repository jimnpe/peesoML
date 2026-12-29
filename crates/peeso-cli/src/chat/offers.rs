//! What `chat` does with a question it can't answer: it is kept in the missed-questions log,
//! looked up online if the user says yes (`--search`) or always wants that (`--search-always`),
//! or queued to think about (`--think`). Nothing is searched without one of the two, and "I'll
//! think about that tonight" is said only once the question is in the queue.

use std::io;
use std::path::{Path, PathBuf};

use answer::research::Target;
use answer::{Answerer, Due, Intent, Reply, Tier, question_of};
use maintenance::Kind;
use understand::calendar::Moment;
use understand::missed::Log;
use understand::research::asks_research;
use understand::Act;
use understand::store::clean;
use understand::talk::{self, yes_no};
use understand::text::normalise;
use understand::thoughts::Queue;

#[path = "promises.rs"]
mod promises;

use super::web::{Lookup, Outcome, Web};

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
    offered: Option<(String, Lookup)>,
    /// The names looked up in this session.
    looked: std::collections::HashSet<String>,
    /// The last question nobody looked up yet, for "can you find out?".
    open: Option<(String, Lookup)>,
    /// The pointer of the last question, when what it stands for was never worked out.
    unclear: Option<String>,
    /// The question whose name it asked for ("who or what do you mean?"), for the next message.
    nameless: Option<String>,
    /// What this session put in the log and the queue, so it can be taken back.
    noted: Vec<String>,
    queued: Vec<String>,
    /// The miss of this turn, not yet in the log: the question and what it was taken for.
    late: Option<(String, String)>,
    /// Where the last reply comes from, by name.
    pub sources: Vec<String>,
    /// How much the last reply needs them named beside it.
    pub due: Due,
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
        Self { personal: personal.to_path_buf(), search, web: (search != Search::Off).then(|| Web::new(overlay)), missed, think, offered: None, looked: Default::default(), open: None, unclear: None, nameless: None, noted: Vec::new(), queued: Vec::new(), late: None, sources: Vec::new(), due: Due::No }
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
        self.sources.clear();
        self.due = Due::No;
        // It comes before anything offered, asked or looked up, and none of that goes on until it
        // is over.
        let crisis = a.crisis_in(line).is_some();
        // Whatever happens to the files, the reply to this one comes.
        if crisis && let Err(e) = self.drop_session() {
            eprintln!("(what this chat had noted could not be deleted: {e})");
        }
        if crisis || a.in_crisis() {
            return Ok(a.answer(line)?.text);
        }
        let tidy = a.tidy(line);
        if let Some((question, look)) = self.offered.take() {
            match yes_no(&tidy).or_else(|| asks_research(&tidy).then_some(true)) {
                Some(true) if maintenance::paused() => {
                    self.offered = Some((question, look));
                    return Ok(a.templates.say("paused_search", &[]));
                }
                Some(true) => return self.look_up(a, &question, &look),
                Some(false) => return Ok(a.templates.say("declined", &[])),
                None if talk::read(&tidy) == Some(Act::Unsure) => {
                    self.offered = Some((question, look));
                    return Ok(a.templates.say("offer_open", &[]));
                }
                None => self.open = Some((question, look)),
            }
        }
        // "Can you find out?": the last question left open, at once.
        if asks_research(&tidy) {
            return match (self.open.take(), self.search) {
                // "It" was never worked out: still which one.
                (None, _) if self.unclear.is_some() => Ok(a.templates.say("research_which", &[("x", self.unclear.as_deref().unwrap_or("it"))])),
                (None, _) => Ok(a.templates.say("research_what", &[])),
                (Some(_), Search::Off) => Ok(a.templates.say("search_off", &[])),
                (Some(open), _) if maintenance::paused() => {
                    self.open = Some(open);
                    Ok(a.templates.say("paused_search", &[]))
                }
                (Some((question, look)), _) => self.look_up(a, &question, &look),
            };
        }
        self.unclear = None;
        let asked_which = self.nameless.take();
        let reply = a.answer(line)?;
        // The name it asked for, unless the line is anything peeso can answer: that comes first.
        if let Some(question) = asked_which
            && matches!(&reply.intent, Intent::Unclear(x) if x.is_empty())
            && let Some((name, typed)) = a.bare_name(&tidy)
        {
            return self.named(a, question, name, typed);
        }
        if !matches!(reply.intent, Intent::Talk(_) | Intent::Wrong(_) | Intent::Sources) {
            self.sources = a.sources();
            let states = (matches!(reply.tier, Tier::Plain | Tier::Inherited) || !reply.facts.is_empty()) && reply.intent != Intent::Credit;
            self.due = if states { a.due() } else { Due::No };
        }
        // A line that asked nothing is no missed question.
        let asked = reply.intent != Intent::Unclear(String::new());
        if self.missed && asked && matches!(reply.tier, Tier::DontKnow | Tier::Asked) {
            self.late = Some((line.to_string(), guess(&reply)));
        }
        // "What is my tax rate?" is no question for a web page, but one to think about.
        let target = if reply.tier == Tier::DontKnow { a.target(line, &reply) } else { Target::Nothing };
        let own = target == Target::Nothing;
        if reply.tier != Tier::DontKnow || own && question_of(&reply.intent).is_none() {
            if !matches!(reply.intent, Intent::Talk(_)) {
                self.open = None;
            }
            // The conversational engine, when on, phrases it; otherwise chat's own sentence.
            return gate.say(a, &reply);
        }
        let question = full(&tidy, &reply);
        if target == Target::Private {
            return Ok(a.templates.say("birthplace_private", &[]));
        }
        let look = match target {
            Target::Name { name, typed, question } => Lookup { name, typed, question, newer: a.wants_newer(&reply) },
            Target::Which if self.search != Search::Off => {
                self.nameless = Some(question);
                return Ok(format!("{} {}", reply.text, a.templates.say("research_name", &[])));
            }
            // "When was it founded?" with nothing said before: which one, before any search.
            Target::Unclear(word) if self.search != Search::Off => {
                let text = format!("{} {}", reply.text, a.templates.say("research_which", &[("x", &word)]));
                self.unclear = Some(word);
                return Ok(text);
            }
            _ => return self.promise(a, &question, reply.text.clone(), false),
        };
        let shown = a.shown_name(&look.name, &look.typed);
        // Looked up once already this session, with nothing that answers it: no second offer.
        if self.looked.contains(&look.name) {
            return Ok(if look.newer { reply.text } else { a.templates.say("search_none", &[("x", &shown)]) });
        }
        let shown = if a.net.find(&shown).is_some() { a.templates.say("the_term", &[]) } else { shown };
        self.open = Some((question.clone(), look.clone()));
        match if maintenance::paused() { Search::Off } else { self.search } {
            Search::Always => self.look_up(a, &question, &look),
            Search::Ask => {
                // "Not that I know of …" says more than that it doesn't know.
                let bare = reply.text == a.templates.say("unknown", &[]);
                let text = if look.newer { format!("{} {}", reply.text, a.templates.say("offer_newer", &[])) } else if bare { a.templates.say("offer_search", &[("x", &shown)]) } else { format!("{} {}", reply.text, a.templates.say("offer_search_too", &[("x", &shown)])) };
                self.offered = Some((question, look));
                Ok(text)
            }
            Search::Off => self.promise(a, &question, reply.text.clone(), false),
        }
    }

    /// The name given after "who or what do you mean?": offered like any other, and sent only on
    /// a yes, unless it is to look up without asking.
    fn named(&mut self, a: &mut Answerer, question: String, name: String, typed: String) -> io::Result<String> {
        let shown = a.shown_name(&name, &typed);
        if self.looked.contains(&name) {
            return Ok(a.templates.say("search_none", &[("x", &shown)]));
        }
        let look = Lookup { name, typed, question: question.clone(), newer: false };
        match self.search {
            _ if maintenance::paused() => Ok(a.templates.say("paused_search", &[])),
            Search::Always => self.look_up(a, &question, &look),
            _ => {
                self.open = Some((question.clone(), look.clone()));
                self.offered = Some((question, look));
                Ok(a.templates.say("offer_search_too", &[("x", &shown)]))
            }
        }
    }

    /// No question is waiting for a name any more: something else was done with the last line.
    pub fn moved_on(&mut self) {
        self.nameless = None;
    }

    /// Whether `text`, a reply of this conversation from before a restart, made an offer that
    /// `line` answers. Then the offer stands again, for `question`.
    pub fn stands(&mut self, a: &mut Answerer, text: &str, question: &str, line: &str, gate: &mut super::converse::Gate) -> io::Result<()> {
        let offer = a.templates.say("offer_search_too", &[("x", "\u{0}")]);
        let offered = offer.split('\u{0}').next().is_some_and(|start| !start.is_empty() && text.contains(start));
        if self.search == Search::Ask && offered && (yes_no(&a.tidy(line)).is_some() || asks_research(line)) {
            self.turn(a, question, gate)?;
            // The offer for a name that was asked for: the line it came from is the name.
            if self.offered.is_none()
                && let Some((name, typed)) = a.bare_name(&a.tidy(question))
            {
                self.named(a, question.to_string(), name, typed)?;
            }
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
        (self.offered, self.open, self.unclear, self.nameless, self.late) = (None, None, None, None, None);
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

    fn look_up(&mut self, a: &mut Answerer, question: &str, look: &Lookup) -> io::Result<String> {
        let web = self.web.as_mut().expect("offered only with search on");
        self.open = None;
        self.looked.insert(look.name.clone());
        match web.answer(a, look)? {
            Outcome::Found(found) => {
                self.sources = a.sources();
                Ok(found)
            }
            Outcome::Missed(miss, site) => {
                let name = a.shown_name(&look.name, &look.typed);
                let text = a.templates.say(super::web::missed(miss), &[("x", &name), ("site", &site)]);
                self.promise(a, question, text, true)
            }
        }
    }
}
