//! "What's a buick?": a brand or company is told as what the almanac says it is, when the
//! dictionaries have no ordinary thing of that name.

use storage_mmap::Relation;
use understand::question::{Kind, Question};

use crate::define::as_typed;
use crate::fact::Fact;
use crate::intent::Intent;
use crate::roles::Role;
use crate::{Answerer, Credit, Reply, Tier};

/// Words of the almanac's sorts that make a thing a brand or a company.
const SORTS: [&str; 10] = ["company", "brand", "business", "enterprise", "manufacturer", "corporation", "conglomerate", "retailer", "service", "community"];

/// Whether the almanac writes a name as it was typed ("The Witcher" for "Witcher").
fn named_so(name: &str, typed: &str) -> bool {
    name == typed || name.strip_prefix("The ") == Some(typed)
}

impl Answerer {
    /// `x` as typed, when it was written as a name: with a capital.
    pub(crate) fn written_name(&self, x: &str, line: &str) -> Option<String> {
        Some(as_typed(line, x).to_string()).filter(|w| w.starts_with(char::is_uppercase))
    }

    /// Whether the almanac knows something written just so.
    pub(crate) fn almanac_name(&self, x: &str, line: &str) -> Option<(String, String)> {
        let typed = self.written_name(x, line)?;
        self.knowledge.almanacs.iter().find_map(|a| a.find(x).into_iter().find(|(_, i)| named_so(&i.name, &typed)).map(|(_, i)| (typed.clone(), i.kind)))
    }

    pub(crate) fn company(&mut self, x: &str, line: &str) -> Option<Reply> {
        if self.net.find(x).is_some() {
            return None;
        }
        // "A ford" is a crossing; "Ford", written so, the company.
        let written = self.written_name(x, line);
        let ordinary = self.knowledge.dictionaries.iter().any(|d| d.senses(x).iter().any(|s| s.pos == "noun" && s.word == s.word.to_lowercase()));
        if ordinary && written.is_none() {
            return None;
        }
        // The best known thing written so ("SEAT"), else the best known of that name: a lesser
        // namesake isn't meant.
        let (item, credit) = self.knowledge.almanacs.iter().find_map(|a| {
            let found = a.find(x);
            let so = written.as_ref().and_then(|w| found.iter().position(|(_, i)| named_so(&i.name, w)));
            let (_, item) = found.into_iter().nth(so.unwrap_or(0))?;
            Some((self.never.keep(item)?, a.credit.clone()))
        })?;
        if !item.kind.split(' ').any(|w| SORTS.contains(&w)) {
            return None;
        }
        Some(self.of_kind(item, credit))
    }

    /// The next meaning of `x` that may be said, when the one picked may not: what the almanac
    /// says the best known thing of that name is.
    pub(crate) fn next_meaning(&mut self, x: &str) -> Option<Reply> {
        if self.net.find(x).is_some() {
            return None;
        }
        let found = self.knowledge.almanacs.iter().find_map(|a| {
            let mut items = a.find(x).into_iter().filter_map(|(_, i)| self.never.keep(i));
            items.find(|i| !i.kind.is_empty() && self.may_tell(&i.name, &i.kind)).map(|i| (i, a.credit.clone()))
        });
        found.map(|(item, credit)| self.of_kind(item, credit))
    }

    fn of_kind(&mut self, item: almanac::Item, credit: String) -> Reply {
        let article = if item.kind.starts_with(['a', 'e', 'i', 'o']) { "an" } else { "a" };
        let text = self.templates.say("company", &[("x", &item.name), ("y", &format!("{article} {}", item.kind))]);
        let fact = Fact {
            role: Role::Description,
            from: item.name.clone(), relation: Relation::IsA, to: item.kind.clone(), incoming: false, weight: 1.0, sources: 1, credits: vec![credit.clone()],
            text: Some(text.clone()), matched: 1.0, sense: 0, ids: (0, 0),
        };
        (self.last, self.last_facts) = (Credit::Sources(vec![credit]), vec![fact.clone()]);
        self.history.push(Question::new(Kind::What, &item.name, ""));
        Reply { text, facts: vec![fact], intent: Intent::Worked, tier: Tier::Plain }
    }
}
