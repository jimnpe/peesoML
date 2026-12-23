//! Questions peesoML promised to think about (`<personal>.thoughts`). "I'll think about that
//! tonight" is only said once the question is in this file, and every question in it is
//! reported back in a later session, also when nothing was found. A reported one is removed.

use std::io;
use std::path::{Path, PathBuf};

use crate::store::{beside, clean, read, write};
use crate::text::normalise;

const HEADER: &str = "Questions to think about: id, asked on, status, may search, question, what was found";

/// Most questions waiting at once: a promise is only made when it can be kept.
pub const MOST: usize = 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Waiting,
    Found,
    NoLuck,
}

impl Status {
    pub fn name(self) -> &'static str {
        match self {
            Status::Waiting => "waiting",
            Status::Found => "found",
            Status::NoLuck => "no-luck",
        }
    }

    fn parse(s: &str) -> Option<Self> {
        [Status::Waiting, Status::Found, Status::NoLuck].into_iter().find(|x| x.name() == s)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Thought {
    pub id: u32,
    pub date: String,
    pub status: Status,
    /// The user agreed to an online search for this question.
    pub search: bool,
    pub question: String,
    pub answer: String,
}

pub struct Queue {
    path: PathBuf,
    pub items: Vec<Thought>,
}

impl Queue {
    pub fn open(personal: &Path) -> io::Result<Self> {
        let path = beside(personal, ".thoughts");
        let items = read(&path)?
            .into_iter()
            .filter_map(|r| {
                let [id, date, status, search, question, answer] = <[String; 6]>::try_from(r).ok()?;
                Some(Thought { id: id.parse().ok()?, date, status: Status::parse(&status)?, search: search == "yes", question, answer })
            })
            .collect();
        Ok(Self { path, items })
    }

    fn save(&self) -> io::Result<()> {
        let row = |t: &Thought| vec![t.id.to_string(), t.date.clone(), t.status.name().into(), if t.search { "yes" } else { "no" }.into(), t.question.clone(), t.answer.clone()];
        write(&self.path, HEADER, self.items.iter().map(row))
    }

    /// Queues a question. `false` when the queue is full, so no promise may be made.
    pub fn add(&mut self, question: &str, search: bool, date: &str) -> io::Result<bool> {
        let key = normalise(question);
        if let Some(t) = self.items.iter_mut().find(|t| normalise(&t.question) == key) {
            t.search |= search;
        } else {
            if self.items.len() >= MOST {
                return Ok(false);
            }
            let id = self.items.iter().map(|t| t.id).max().unwrap_or(0) + 1;
            self.items.push(Thought { id, date: date.into(), status: Status::Waiting, search, question: clean(question), answer: String::new() });
        }
        self.save()?;
        Ok(true)
    }

    pub fn find(&self, question: &str) -> Option<u32> {
        let key = normalise(question);
        self.items.iter().find(|t| normalise(&t.question) == key).map(|t| t.id)
    }

    /// Notes what thinking about a question gave (`None`: no luck).
    pub fn finish(&mut self, id: u32, answer: Option<&str>) -> io::Result<()> {
        if let Some(t) = self.items.iter_mut().find(|t| t.id == id) {
            t.status = if answer.is_some() { Status::Found } else { Status::NoLuck };
            t.answer = clean(answer.unwrap_or(""));
        }
        self.save()
    }

    pub fn delete(&mut self, id: u32) -> io::Result<()> {
        let n = self.items.len();
        self.items.retain(|t| t.id != id);
        if self.items.len() == n {
            return Err(io::Error::new(io::ErrorKind::NotFound, format!("no question {id} to think about")));
        }
        self.save()
    }
}
