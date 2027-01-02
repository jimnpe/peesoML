//! How a reply came about, for a report of a bad one: what was asked in full, what it was taken
//! for, and which facts were used or passed over and why. Kept for the last reply only, by
//! whoever answers; the facts passed over are looked up again only when a report needs them.

use crate::turn::question_of;
use crate::{Answerer, Credit, Fact, Intent, MAX_FACTS, Reply, Tier};

/// Most facts passed over that a report lists.
const SHOWN: usize = 12;

#[derive(Clone, Debug)]
pub struct Trace {
    /// The question in full: "when was Ada Blick born?" for "and when was she born?".
    pub line: String,
    pub intent: Intent,
    pub tier: Tier,
    pub facts: Vec<Fact>,
    pub credits: Vec<String>,
    /// The words of the topics before it, which pick word senses.
    recent: Vec<String>,
    /// Facts the fairness check held back.
    held: usize,
}

fn fact(f: &Fact) -> String {
    format!("{} {} {} (weight {:.1}, {} source{}; {})", f.from, f.relation.name(), f.to, f.confidence(), f.sources, if f.sources == 1 { "" } else { "s" }, f.credits.join(", "))
}

impl Answerer {
    pub(crate) fn trace_of(&self, line: String, reply: &Reply, recent: Vec<String>) -> Trace {
        let credits = match &self.last {
            Credit::Sources(s) => s.clone(),
            Credit::Personal(origin) => vec![origin.clone()],
            _ => Vec::new(),
        };
        Trace { line, intent: reply.intent.clone(), tier: reply.tier, facts: reply.facts.clone(), credits, recent, held: self.knowledge.withheld.borrow().len() }
    }

    /// How the last reply came about. `None` when nothing was read for it (a yes to an offer to
    /// search, the crisis line).
    pub fn take_trace(&mut self) -> Option<Trace> {
        self.trace.take()
    }

    /// The names of the knowledge sources that are loaded.
    pub fn loaded(&self) -> Vec<String> {
        let k = &self.knowledge;
        let graphs = k.graphs.iter().chain(&k.packs).chain(&k.online).map(|g| g.dataset().to_string());
        let mut out: Vec<String> = graphs.chain(k.lods.iter().map(|l| l.source.clone())).chain(k.almanacs.iter().map(|a| a.credit.clone())).chain(k.dictionaries.iter().map(|d| d.credit.clone())).collect();
        out.extend(k.seed.is_some().then(|| "common-sense seed pack".to_string()));
        out.dedup();
        out
    }

    /// `t` line by line: how the question was understood, the facts used, and those passed over.
    pub fn explain(&mut self, t: &Trace) -> Vec<String> {
        let mut out = vec![format!("Read as: {}", t.line), format!("Taken for: {:?}", t.intent), format!("Kind of reply: {:?}", t.tier)];
        out.extend(t.facts.iter().map(|f| format!("Used: {}", fact(f))));
        out.push(format!("Credited to: {}", if t.credits.is_empty() { "no source".into() } else { t.credits.join("; ") }));
        if t.held > 0 {
            out.push(format!("Passed over: {} held back by the fairness check", t.held));
        }
        if question_of(&t.intent).is_none() && !matches!(t.intent, Intent::Unknown(_)) {
            return out;
        }
        self.knowledge.recent.clone_from(&t.recent);
        let same = |a: &Fact, b: &Fact| (&a.from, a.relation, &a.to, a.incoming) == (&b.from, b.relation, &b.to, b.incoming);
        let all = self.candidates(&t.intent, &t.line);
        let over: Vec<&Fact> = all.iter().filter(|f| !t.facts.iter().any(|u| same(u, f))).collect();
        let best = t.facts.first();
        for f in over.iter().take(SHOWN) {
            let why = if f.matched < self.cfg.seed_match {
                "the question has too few of its words".to_string()
            } else if f.confidence() < self.cfg.plain {
                format!("below the cut-off of {}", self.cfg.plain)
            } else if let Some(b) = best.filter(|b| (b.relation, b.incoming) != (f.relation, f.incoming)) {
                format!("{} comes first for this question", b.relation.name())
            } else if best.is_some_and(|b| f.support() < self.cfg.ratio * b.support()) {
                "much less support than the one used".to_string()
            } else if t.facts.len() >= MAX_FACTS {
                format!("a reply has at most {MAX_FACTS} facts")
            } else {
                "another step answered, or sources disagree on it".to_string()
            };
            out.push(format!("Passed over: {}: {why}", fact(f)));
        }
        if over.len() > SHOWN {
            out.push(format!("Passed over: {} more", over.len() - SHOWN));
        }
        self.knowledge.withheld.borrow_mut().clear();
        out
    }
}
