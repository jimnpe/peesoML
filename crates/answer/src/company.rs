//! "What's a buick?": a brand or company is told as what the almanac says it is, when the
//! dictionaries have no ordinary thing of that name.

use almanac::Prop;
use storage_mmap::Relation;
use understand::question::{Kind, Question};

use crate::define::as_typed;
use crate::fact::Fact;
use crate::intent::Intent;
use crate::roles::Role;
use crate::{Answerer, Credit, Reply, Tier};

/// Words of the almanac's sorts that make a thing a brand or a company.
const SORTS: [&str; 10] = ["company", "brand", "business", "enterprise", "manufacturer", "corporation", "conglomerate", "retailer", "service", "community"];

impl Answerer {
    pub(crate) fn company(&mut self, x: &str, line: &str) -> Option<Reply> {
        if self.net.find(x).is_some() {
            return None;
        }
        // "A ford" is a crossing; "Ford", written so, the company.
        let written = as_typed(line, x).starts_with(char::is_uppercase);
        let ordinary = self.knowledge.dictionaries.iter().any(|d| d.senses(x).iter().any(|s| s.pos == "noun" && s.word == s.word.to_lowercase()));
        if ordinary && !written {
            return None;
        }
        // The best known thing of that name, or nothing: a lesser namesake isn't meant.
        let (item, credit) = self.knowledge.almanacs.iter().find_map(|a| {
            let (_, top) = a.find(x).into_iter().next()?;
            Some((self.never.keep(top)?, a.credit.clone()))
        })?;
        if !item.kind.split(' ').any(|w| SORTS.contains(&w)) {
            return None;
        }
        let seat = item.of(Prop::In).into_iter().find(|f| f.source.starts_with("P159 ")).map(|f| f.value.clone());
        let article = if item.kind.starts_with(['a', 'e', 'i', 'o']) { "an" } else { "a" };
        let sort = format!("{article} {}", item.kind);
        let text = match &seat {
            Some(place) => self.templates.say("company_in", &[("x", &item.name), ("y", &sort), ("place", place)]),
            None => self.templates.say("company", &[("x", &item.name), ("y", &sort)]),
        };
        let fact = Fact {
            role: Role::Description,
            from: item.name.clone(), relation: Relation::IsA, to: item.kind.clone(), incoming: false, weight: 1.0, sources: 1, credits: vec![credit.clone()],
            text: Some(text.clone()), matched: 1.0, sense: 0, ids: (0, 0),
        };
        (self.last, self.last_facts) = (Credit::Sources(vec![credit]), vec![fact.clone()]);
        self.history.push(Question::new(Kind::What, &item.name, ""));
        Some(Reply { text, facts: vec![fact], intent: Intent::Worked, tier: Tier::Plain })
    }
}
