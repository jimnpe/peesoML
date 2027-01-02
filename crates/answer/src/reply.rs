//! What a turn gives back.

use storage_mmap::Relation;

use crate::{Answerer, Fact, Intent, RECENT_REPLIES, render, sense_pool};

/// Where the last answer came from, for "where did you learn that?".
#[derive(Clone, Debug, PartialEq)]
pub enum Credit {
    Nothing,
    Sources(Vec<String>),
    /// Where the remembered record came from ("told by user on 2026-12-19 (record 3)").
    Personal(String),
    /// Worked out here, from no source: the template that says how.
    Own(&'static str),
    NoFacts,
}

/// Whether a reply states facts or says it doesn't know.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tier {
    Plain,
    /// No direct fact: the answer comes hedged from an IsA parent (see `inherit`).
    Inherited,
    DontKnow,
    /// Asked back what was meant.
    Asked,
    /// Someone may be in danger: the crisis line (see `crisis`).
    Crisis,
    /// Asked about a group stereotype the fairness check holds back: "that's a stereotype, not a fact".
    Stereotype,
}

#[derive(Clone, Debug)]
pub struct Reply {
    pub text: String,
    pub facts: Vec<Fact>,
    pub intent: Intent,
    pub tier: Tier,
}

impl Reply {
    /// Whether every fact in the reply is about `name`: said of it, or saying it. After a
    /// look-up for `name`, nothing else is an answer. A reply with no facts passes.
    pub fn is_about(&self, name: &str) -> bool {
        let has = |x: &str| format!(" {} ", understand::text::normalise(x)).contains(&format!(" {} ", understand::text::normalise(name)));
        self.facts.iter().all(|f| has(&f.from) || has(&f.to))
    }
}

/// "What is X?" says what X is before what it can do: the facts [`crate::select`] shows, after
/// the kinds it has, when the best of them is something else.
pub(crate) fn kind_first(ranked: &[crate::Fact], cfg: &crate::Config) -> (Vec<crate::Fact>, Tier) {
    let is_a = |f: &crate::Fact| says_what(f) && f.text.is_none();
    let (first, tier) = crate::select(ranked, cfg);
    let (mut shown, kind) = crate::select(&ranked.iter().filter(|f| is_a(f)).cloned().collect::<Vec<_>>(), cfg);
    if first.first().is_none_or(is_a) || kind == Tier::DontKnow {
        return (first, tier);
    }
    shown.extend(first.into_iter().take(1));
    (shown, kind)
}

/// Whether a fact says what its thing is: a kind of something, or a pack's own words on it.
pub(crate) fn says_what(f: &Fact) -> bool {
    f.text.is_some() || f.relation == Relation::IsA && !f.incoming
}

impl Answerer {
    /// Forgets the recent topics (each paired-test question stands alone).
    pub fn reset_topics(&mut self) {
        self.topics.clear();
        self.history.clear();
        self.said.clear();
        self.pending = None;
        self.trace = None;
        self.crisis = None;
        self.last_facts.clear();
        self.defined = Default::default();
    }

    pub(crate) fn plain(&self, name: &str, vars: &[(&str, &str)], intent: Intent) -> Reply {
        Reply { text: self.templates.say(name, vars), facts: Vec::new(), intent, tier: Tier::Plain }
    }

    pub(crate) fn dont_know(&mut self, intent: Intent) -> Reply {
        (self.last, self.last_facts) = (Credit::NoFacts, Vec::new());
        Reply { text: crate::hedge::dont_know(&self.templates, &intent), facts: Vec::new(), intent, tier: Tier::DontKnow }
    }

    /// Keeps the words of the facts told as a recent topic.
    pub(crate) fn heard_of(&mut self, facts: &[Fact]) {
        self.topics.push_back(facts.iter().flat_map(|f| sense_pool::content_words(&format!("{} {}", f.from, f.to))).collect());
        if self.topics.len() > RECENT_REPLIES {
            self.topics.pop_front();
        }
    }

    /// "What is X?" when nothing says what X is: that it isn't known, and what is known besides.
    pub(crate) fn only_known(&mut self, intent: Intent, facts: Vec<Fact>) -> Reply {
        self.heard_of(&facts);
        self.last = Credit::Sources(render::credits(&facts));
        self.last_facts = facts.clone();
        let fact = render::compose(&self.templates, &intent, &facts, crate::hedged(&facts, &self.cfg));
        let text = self.templates.say("only_known", &[("x", render::subject(&intent)), ("fact", &fact)]);
        Reply { text, facts, intent, tier: Tier::DontKnow }
    }
}

#[cfg(test)]
mod tests {
    use super::{Intent, Reply, Tier};
    use crate::{Fact, roles::Role};
    use storage_mmap::Relation;

    #[test]
    fn a_fact_about_another_word_is_no_answer_about_the_name() {
        let fact = |from: &str, to: &str| Fact { from: from.into(), relation: Relation::IsA, to: to.into(), incoming: false, weight: 1.0, sources: 1, credits: Vec::new(), text: None, matched: 1.0, sense: 0, ids: (0, 0), role: Role::Definition };
        let reply = |facts| Reply { text: String::new(), facts, intent: Intent::Talk(understand::Act::Thanks), tier: Tier::Plain };
        assert!(reply(vec![fact("The Zorvat", "boat maker"), fact("kayak", "zorvat model")]).is_about("zorvat"));
        assert!(!reply(vec![fact("zorvat", "boat maker"), fact("boat", "vehicle")]).is_about("zorvat"));
        assert!(!reply(vec![fact("zorvats", "boats")]).is_about("zorvat"));
    }
}
