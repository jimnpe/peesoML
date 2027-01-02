//! Capitals from any source: "The capital of Spain is Madrid.", whether an almanac, ConceptNet
//! or a pack knows it. ConceptNet keeps them under names such as "capital of spain", which made
//! a sentence about that name. A word that a dictionary has only as an ordinary one is no city.

use almanac::with_the;
use dictionary::NAME;
use storage_mmap::Relation;
use understand::question::{Kind, Question};
use understand::records::{self, Asked};
use understand::text::normalise;

use crate::again::Subject;
use crate::fact::{Fact, merge, rank};
use crate::templates::capitalise;
use crate::{Answerer, Credit, Intent, Reply, Tier, render};

const SMALL: [&str; 5] = ["of", "the", "and", "in", "on"];
const NAMES: [&str; 3] = ["capital of", "capital city of", "capital of the"];
/// Fewer capitals than this are told; more means the name stands for something else.
const MOST: usize = 2;

/// "Is Madrid the capital of Spain?": the city and the place.
fn asks_whether(line: &str) -> Option<(String, String)> {
    let t = normalise(line);
    let t = t.strip_prefix("is ").or_else(|| t.strip_prefix("isn't "))?;
    let (city, place) = [" the capital of ", " the capital city of ", " a capital of ", " capital of "].iter().find_map(|m| t.split_once(m))?;
    let fits = |s: &str| !s.is_empty() && s.split(' ').count() <= 5 && !["it", "that", "this", "there", "what"].contains(&s);
    (fits(city) && fits(place)).then(|| (city.trim_end_matches(" really").to_string(), place.to_string()))
}

fn by_rule(name: &str) -> String {
    let name = name.strip_prefix("the ").unwrap_or(name);
    let word = |(i, w): (usize, &str)| match w {
        "s" if i > 0 => "'s".to_string(),
        "st" => "St.".to_string(),
        w if SMALL.contains(&w) => w.to_string(),
        w if w.contains('.') || w == "dc" => w.to_uppercase(),
        w => capitalise(w),
    };
    name.split(' ').enumerate().map(word).collect::<Vec<_>>().join(" ").replace(" 's", "'s")
}

impl Answerer {
    /// The name with its capitals: as a dictionary has it, or else by rule ("new zorbia"). `None`
    /// for an ordinary word.
    fn proper(&self, name: &str) -> Option<String> {
        let name = name.strip_prefix("the ").unwrap_or(name);
        let senses: Vec<_> = self.knowledge.dictionaries.iter().flat_map(|d| d.exact(name)).collect();
        if let Some(s) = senses.iter().find(|s| s.word.chars().any(char::is_uppercase)) {
            return Some(s.word.clone());
        }
        (senses.is_empty() || senses.iter().any(|s| s.pos == NAME)).then(|| by_rule(name))
    }

    /// The capitals of `place` that the graphs name, best first, and their facts.
    fn capitals(&self, place: &str, line: &str) -> Vec<(String, Fact)> {
        let plan = [(Relation::Synonym, false), (Relation::IsA, true), (Relation::Synonym, true), (Relation::IsA, false)];
        let bare = place.strip_prefix("the ").unwrap_or(place);
        let facts = NAMES.iter().flat_map(|n| self.knowledge.graph_facts(&format!("{n} {bare}"), &plan, line)).collect();
        let mut out: Vec<(String, Fact)> = Vec::new();
        for f in rank(merge(facts), &plan) {
            let Some(city) = self.proper(f.answer()) else { continue };
            let plain = |c: &str| c.to_lowercase().replace(['.', ' ', '\''], "");
            if !out.iter().any(|(c, _)| plain(c) == plain(&city)) {
                out.push((city, f));
            }
        }
        // Of several spellings, the one most is known about: "Brussels", not "Bruxelles".
        let known = |c: &str| self.knowledge.graph_facts(&c.to_lowercase(), &[(Relation::IsA, false), (Relation::PartOf, false), (Relation::AtLocation, false), (Relation::Synonym, false), (Relation::RelatedTo, false)], line).len();
        if out.len() > 1 {
            out.sort_by_cached_key(|(c, _)| std::cmp::Reverse(known(c)));
        }
        out
    }

    fn capital_said(&mut self, asked: Asked, name: &str, text: String, facts: Vec<Fact>) -> Reply {
        let text = render::with_online_credit(text, &facts);
        self.last = Credit::Sources(render::credits(&facts));
        self.last_facts = facts.clone();
        self.history.push(Question::new(Kind::What, name, ""));
        self.record = Some(Subject::of(asked));
        self.told_for = Some((vec![name.to_string()], asked));
        Reply { text, facts, intent: Intent::Worked, tier: Tier::Plain }
    }

    /// The answer to a question about a capital, when no record had it.
    pub(crate) fn capital(&mut self, line: &str) -> Option<Reply> {
        let (asked, name) = records::read(line)?;
        if self.net.find(&name).is_some() {
            return None;
        }
        match asked {
            Asked::Capital => {
                let found = self.capitals(&name, line);
                if found.is_empty() || found.len() > MOST {
                    return None;
                }
                let (city, fact) = found.into_iter().next()?;
                let text = self.templates.say("record_capital", &[("x", &with_the(&self.proper(&name).unwrap_or_else(|| by_rule(&name)))), ("y", &with_the(&city)), ("is", "is")]);
                Some(self.capital_said(asked, &name, text, vec![fact]))
            }
            Asked::CapitalOf => {
                let plan = [(Relation::IsA, false), (Relation::Synonym, false), (Relation::Synonym, true)];
                let facts = rank(merge(self.knowledge.graph_facts(&name, &plan, line)), &plan);
                let (place, fact) = facts.into_iter().find_map(|f| Some((f.answer().to_lowercase().strip_prefix("capital of ").and_then(|p| self.proper(p.strip_prefix("the ").unwrap_or(p)))?, f)))?;
                let text = self.templates.say("record_capital_of", &[("x", &self.proper(&name).unwrap_or_else(|| by_rule(&name))), ("y", &with_the(&place)), ("is", "is")]);
                Some(self.capital_said(asked, &name, text, vec![fact]))
            }
            _ => None,
        }
    }

    /// "Is Madrid the capital of Spain?": yes or no, and what the capital is.
    pub(crate) fn capital_whether(&mut self, line: &str) -> Option<Reply> {
        let (city, place) = asks_whether(line)?;
        let plain = format!("what is the capital of {place}");
        let record = self.recorded(&plain, false);
        let sure = record.is_some();
        let same = |c: &str| normalise(c) == city.strip_prefix("the ").unwrap_or(&city);
        let named = !sure && self.capitals(&place, line).iter().any(|(c, _)| same(c));
        let Some(mut r) = record.or_else(|| self.capital(&plain)) else {
            let (x, y) = (by_rule(&city), format!("the capital of {}", with_the(&by_rule(&place))));
            let mut r = self.dont_know(Intent::Unknown(normalise(line)));
            r.text = self.templates.say("none_known", &[("fact", &format!("{x} is {y}"))]);
            return Some(r);
        };
        let yes = named || format!(" {} ", normalise(&r.text).replace(',', "")).contains(&format!(" {} ", city.strip_prefix("the ").unwrap_or(&city)));
        let text = r.text.strip_prefix("The ").map_or(r.text.clone(), |t| format!("the {t}"));
        // Without a record it may be the same city by another name, so there is no "no".
        r.text = match (yes, sure) {
            (true, _) if named => format!("Yes, {} is the capital of {}.", by_rule(&city), with_the(&by_rule(&place))),
            (true, _) => format!("Yes, {text}"),
            (false, true) => format!("No, {text}"),
            (false, false) => r.text,
        };
        r.intent = Intent::Worked;
        self.record = Some(Subject { asked: Asked::Capital, whether: Some(place) });
        Some(r)
    }
}

#[cfg(test)]
mod tests {
    use super::asks_whether;

    #[test]
    fn asks_whether_a_city_is_a_capital() {
        let of = |a: &str, b: &str| Some((a.to_string(), b.to_string()));
        assert_eq!(asks_whether("Is Daxton the capital of Zorbia?"), of("daxton", "zorbia"));
        assert_eq!(asks_whether("is new wug the capital city of the zorbs"), of("new wug", "the zorbs"));
        assert!(["is it the capital of zorbia", "is daxton a city", "what is the capital of zorbia"].iter().all(|l| asks_whether(l).is_none()));
    }
}
