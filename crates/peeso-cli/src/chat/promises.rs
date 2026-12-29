//! "I'll think about that tonight": questions kept for later, and what came of them.

use std::io;

use answer::Answerer;
use understand::calendar::Date;
use understand::thoughts::{Queue, Status};

use super::{Offers, today};

impl Offers {
    /// Adds "I'll think about that tonight." once the question is queued.
    pub(super) fn promise(&mut self, a: &Answerer, question: &str, text: String, search: bool) -> io::Result<String> {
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
        super::super::web::think(a, &self.personal, self.web.as_mut())?;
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
