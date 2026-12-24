//! A question peesoML understands about a word it has no facts for: the same question about a
//! word close in meaning (see `near`). Closeness only proposes. The word must have a fact of
//! the kind asked for, in the sense the usual rules choose, and must not be the asked word's
//! opposite; then the user is asked. A word they confirmed before is used without asking.

use std::io;

use storage_mmap::Relation;
use understand::question::{self, Kind, Question};

use crate::guess::as_typed;
use crate::turn::{Pending, question_of};
use crate::{Answerer, Intent, Reply, Tier, classify};

/// Least closeness worth asking about, chosen on the dev half of the new words.
const CLOSE: f32 = 0.6;
/// Words tried. Finding causes reads the whole image, so there only the nearest one is.
const TRIES: usize = 6;

impl Answerer {
    pub(crate) fn similar(&mut self, line: &str) -> io::Result<Option<Reply>> {
        let Some(q) = question::read(line).or_else(|| question_of(&classify(line))) else { return Ok(None) };
        if !matches!(q.kind, Kind::What | Kind::UsedFor | Kind::Where | Kind::Effects | Kind::Causes) {
            return Ok(None);
        }
        if let Some(meant) = self.aliases.get(&q.x).map(str::to_string) {
            let r = self.answer_unchecked(&Question::new(q.kind, &meant, "").plain())?;
            let text = self.templates.say("going_by", &[("x", &q.x), ("y", &meant), ("answer", &r.text)]);
            // Not the question's own intent: a rephrased reply would lose "By X you mean Y".
            return Ok((r.tier != Tier::DontKnow).then_some(Reply { text, intent: Intent::Worked, ..r }));
        }
        let Some(near) = &self.knowledge.near else { return Ok(None) };
        let tries = if q.kind == Kind::Causes { 1 } else { TRIES };
        // One group of people never stands in for another, nor a group for its nickname.
        if self.knowledge.group(&q.x) {
            return Ok(None);
        }
        let words: Vec<String> = near.of(&q.x).into_iter().filter(|(w, c)| *c >= CLOSE && !self.knowledge.group(w) && self.net.find(w).is_none() && !self.opposed(&q.x, w) && self.same(&q.x, w)).map(|w| w.0).take(tries).collect();
        for word in words {
            let plain = Question::new(q.kind, &word, "").plain();
            if self.has_answer(&plain)? {
                let shown = as_typed(&line.to_lowercase().replacen(&q.x, &word, 1), &Question::new(q.kind, &word, ""), plain.clone());
                let text = self.templates.say("did_you_mean", &[("q", &shown)]);
                self.pending = Some(Pending::Instead(q.x, word, plain.clone()));
                return Ok(Some(Reply { text, facts: Vec::new(), intent: Intent::Unclear(plain), tier: Tier::Asked }));
            }
        }
        Ok(None)
    }

    /// Whether the two mean the same: a source calls them synonyms, a dictionary defines both in
    /// the same words, or one is a form of the other. A question about a word that is only
    /// related would be another question.
    fn same(&self, a: &str, b: &str) -> bool {
        let stem = |x: &str, y: &str| x.len() >= 4 && y.starts_with(x.trim_end_matches(['e', 'y', 's'])) && y.len() <= x.len() + 3;
        let synonyms = |x: &str, y: &str| self.knowledge.graphs.iter().chain(&self.knowledge.packs).any(|g| g.resolve(x).is_some_and(|id| g.outgoing(id, &[Relation::Synonym]).iter().any(|f| f.to == y)));
        let defined = || self.knowledge.dictionaries.iter().any(|d| {
            let of = d.senses(b);
            d.senses(a).iter().any(|s| of.iter().any(|t| t.definition == s.definition))
        });
        stem(a, b) || stem(b, a) || synonyms(a, b) || synonyms(b, a) || defined()
    }

    /// Whether some source calls the two opposites, or different things.
    fn opposed(&self, a: &str, b: &str) -> bool {
        self.knowledge.graphs.iter().any(|g| {
            let says = |x: &str, y: &str| g.resolve(x).is_some_and(|id| g.outgoing(id, &[Relation::Antonym, Relation::DistinctFrom]).iter().any(|f| f.to == y));
            says(a, b) || says(b, a)
        })
    }
}
