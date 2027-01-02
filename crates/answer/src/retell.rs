//! A conversation taken up again: a chat app sends all of it with each message, so what the last
//! questions were about is worked out from them once more. Nothing of it is stored, and nothing
//! in it is carried out again: "remember that …" and "forget that …" said earlier stay done or
//! undone as the personal memory has them now.

use std::io;

use understand::question::{Kind, Question};
use understand::research::asks_research;
use understand::talk::yes_no;
use understand::TURNS;

use crate::parse::parse;
use crate::turn::Pending;
use crate::{Answerer, Credit, Intent, classify};

impl Answerer {
    /// Reads the last questions of `before` again, and what the last reply (`replied`, as the
    /// chat app has it) offered or asked.
    pub(crate) fn retell(&mut self, before: &[String], replied: &str) -> io::Result<()> {
        let mut last = None;
        for line in &before[before.len().saturating_sub(TURNS)..] {
            // What was offered then is done: "yes" stores nothing again. A name asked for is read.
            let open = self.pending.is_some();
            self.pending.take_if(|p| !matches!(p, Pending::Which(_) | Pending::Named(..) | Pending::Meant(_) | Pending::Choose(..)));
            last = None;
            match classify(line) {
                Intent::Remember(s) => {
                    self.record = None;
                    let subject = parse(&s).subject;
                    if !subject.is_empty() {
                        self.history.push(Question::new(Kind::What, &subject, ""));
                    }
                }
                Intent::Forget(_) => self.record = None,
                Intent::Wrong(_) | Intent::Slang(_) | Intent::Credit | Intent::Sources => {}
                // "Yes" to nothing this has asked: an offer to look the question up.
                _ if !open && (yes_no(line) == Some(true) || asks_research(line)) => {
                    self.resumed();
                    last = Some(self.turn(&self.tidy(line))?);
                }
                _ => last = Some(self.turn(&self.tidy(line))?),
            }
        }
        // What peesoML said then counts, not what it would say now: a fact forgotten or learnt
        // since makes these differ, and then there is nothing to credit, flag or say yes to.
        if !last.is_some_and(|r| !r.text.is_empty() && replied.contains(&r.text)) {
            self.pending = None;
            (self.last, self.last_facts) = (Credit::Nothing, Vec::new());
        }
        Ok(())
    }
}
