//! The missed-questions log (`<personal>.missed`): every question that ended in "I don't know"
//! or in asking back. It stays on the user's own machine, is never sent anywhere, and can be
//! read, labelled, ignored and deleted (`peeso-cli missed`). Modelled on Tock Studio's
//! labelling screen: the sentence, what it was taken for, and a corrected label.

use std::io;
use std::path::{Path, PathBuf};

use crate::store::{beside, clean, read, write};
use crate::text::normalise;

const HEADER: &str = "Questions peesoML couldn't answer: id, first asked, times, status, understood as, label, key words, question";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Missed {
    pub id: u32,
    pub date: String,
    pub times: u32,
    /// "open", "labelled" or "ignored".
    pub status: String,
    /// The question type the rules took it for ("unknown" when none).
    pub guess: String,
    /// The type it should have been, given by the reviewer.
    pub label: String,
    pub words: String,
    pub question: String,
}

pub struct Log {
    path: PathBuf,
    pub items: Vec<Missed>,
}

fn none(id: u32) -> io::Error {
    io::Error::new(io::ErrorKind::NotFound, format!("no missed question {id}"))
}

impl Log {
    pub fn open(personal: &Path) -> io::Result<Self> {
        let path = beside(personal, ".missed");
        let items = read(&path)?
            .into_iter()
            .filter_map(|r| {
                let [id, date, times, status, guess, label, words, question] = <[String; 8]>::try_from(r).ok()?;
                Some(Missed { id: id.parse().ok()?, date, times: times.parse().ok()?, status, guess, label, words, question })
            })
            .collect();
        Ok(Self { path, items })
    }

    fn save(&self) -> io::Result<()> {
        let row = |m: &Missed| vec![m.id.to_string(), m.date.clone(), m.times.to_string(), m.status.clone(), m.guess.clone(), m.label.clone(), m.words.clone(), m.question.clone()];
        write(&self.path, HEADER, self.items.iter().map(row))
    }

    /// Adds a question, or counts it again when it was missed before.
    pub fn add(&mut self, question: &str, guess: &str, date: &str) -> io::Result<()> {
        let key = normalise(question);
        match self.items.iter_mut().find(|m| normalise(&m.question) == key) {
            Some(m) => m.times += 1,
            None => {
                let id = self.items.iter().map(|m| m.id).max().unwrap_or(0) + 1;
                self.items.push(Missed { id, date: date.into(), times: 1, status: "open".into(), guess: guess.into(), label: String::new(), words: String::new(), question: clean(question) });
            }
        }
        self.save()
    }

    /// Takes back one [`Log::add`].
    pub fn undo(&mut self, question: &str) -> io::Result<()> {
        let key = normalise(question);
        for m in self.items.iter_mut().filter(|m| normalise(&m.question) == key) {
            m.times = m.times.saturating_sub(1);
        }
        self.items.retain(|m| m.times > 0);
        self.save()
    }

    fn change(&mut self, id: u32, f: impl FnOnce(&mut Missed)) -> io::Result<&Missed> {
        let at = self.items.iter().position(|m| m.id == id).ok_or_else(|| none(id))?;
        f(&mut self.items[at]);
        self.save()?;
        Ok(&self.items[at])
    }

    pub fn label(&mut self, id: u32, label: &str, words: &str) -> io::Result<&Missed> {
        self.change(id, |m| (m.status, m.label, m.words) = ("labelled".into(), label.into(), words.into()))
    }

    pub fn ignore(&mut self, id: u32) -> io::Result<&Missed> {
        self.change(id, |m| m.status = "ignored".into())
    }

    pub fn delete(&mut self, id: u32) -> io::Result<()> {
        let n = self.items.len();
        self.items.retain(|m| m.id != id);
        if self.items.len() == n { Err(none(id)) } else { self.save() }
    }
}
