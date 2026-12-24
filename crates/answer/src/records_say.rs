//! Puts a record's facts into a sentence: past tense for what has ended, the verb that fits the
//! thing, and enough of a name to know which one is meant.

use std::path::{Path, PathBuf};

use almanac::{Fact, Item, Prop, Sort, key, with_the};
use understand::records::Asked;
use understand::text::normalise;

use crate::Answerer;
use crate::records::{asks_event, is_area, prop};
use crate::templates::join;

/// How the user says it was founded, said back the same way where it fits.
const FOUNDING: [&str; 5] = ["established", "created", "formed", "started", "founded"];
/// "The Guam" is said by nobody, even when the question has it.
const NO_THE: [&str; 12] = ["city", "town", "village", "municipality", "country", "territory", "state", "county", "seat", "capital", "settlement", "province"];

/// "2103778" → "2,103,778".
fn grouped(n: &str) -> String {
    let mut out = String::new();
    for (i, c) in n.chars().enumerate() {
        if i > 0 && (n.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

fn named<'a>(facts: impl Iterator<Item = &'a Fact>) -> String {
    join(&facts.map(|f| with_the(&f.value)).collect::<Vec<_>>())
}

/// "founded Wug Works and co-founded Dax Corps": one part for each verb.
fn deeds(facts: &[&Fact]) -> String {
    let mut parts: Vec<(&str, Vec<&Fact>)> = Vec::new();
    for f in facts {
        let did = f.sort.did(f.shared);
        match parts.iter_mut().find(|p| p.0 == did) {
            Some(p) => p.1.push(f),
            None => parts.push((did, vec![f])),
        }
    }
    parts.iter().map(|(did, f)| format!("{did} {}", named(f.iter().copied()))).collect::<Vec<_>>().join(", and ")
}

/// Your own "never say" list, beside what you told peesoML.
pub(crate) fn never_path(personal: &Path) -> PathBuf {
    PathBuf::from(format!("{}.never-say", personal.display()))
}

impl Answerer {
    /// The area that tells `item` from a namesake as well known as it or better.
    fn apart(&self, item: &Item) -> Option<String> {
        let area = item.facts.iter().rfind(|f| is_area(f)).or_else(|| item.of(Prop::In).first().copied())?;
        let found = self.knowledge.almanacs.iter().flat_map(|a| a.find(&item.name));
        let rival = found.into_iter().any(|(_, i)| i.id != item.id && key(&i.name) == key(&item.name) && i.links >= item.links && !i.of(Prop::In).is_empty());
        (rival && key(&area.value) != key(&item.name)).then(|| area.value.clone())
    }

    /// `the`: the user said "the" before the name; `other`: a second item told beside this one.
    pub(crate) fn told_of(&self, item: &Item, asked: Asked, line: &str, the: bool, other: Option<&Item>) -> String {
        let facts = item.of(prop(asked));
        let first = facts[0].value.as_str();
        let mut x = with_the(&item.name);
        if the && x == item.name && !item.name.to_lowercase().starts_with("the ") && !(!item.name.contains(' ') && item.kind.split(' ').any(|w| NO_THE.contains(&w))) {
            x = format!("the {x}");
        }
        if let Some(other) = other {
            // Two people are told apart by when they were born, two towns by where they are,
            // anything else by what it is.
            let born = item.of(Prop::Born).first().filter(|_| asked != Asked::Born).map(|f| format!("born {}", f.value));
            let area = || item.facts.iter().rfind(|f| is_area(f)).or_else(|| item.of(Prop::In).first().copied()).filter(|_| other.kind == item.kind).map(|f| f.value.clone());
            x = format!("{x} ({})", born.or_else(area).unwrap_or_else(|| item.kind.clone()));
        } else if asked != Asked::In
            && let Some(area) = self.apart(item)
        {
            x = format!("{x}, {area},");
        }
        let was = facts.iter().all(|f| f.was);
        let (is, are, has) = if was { ("was", "were", "had") } else { ("is", "are", "has") };
        let list = named(facts.iter().copied());
        let asked_verb = FOUNDING.into_iter().find(|v| normalise(line).contains(v));
        let say = |name: &str, y: &str| self.templates.say(name, &[("x", &x), ("y", y), ("is", is), ("are", are), ("has", has)]);
        let made = |verb: &str| self.templates.say("record_founder", &[("x", &x), ("y", &list), ("verb", verb)]);
        match asked {
            Asked::Born => say("record_born", first),
            Asked::Died => say("record_died", first),
            Asked::BornIn => say("record_born_in", &list),
            Asked::Founded => self.templates.say("record_founded", &[("x", &x), ("y", first), ("began", &item.sort.began(asked_verb))]),
            Asked::Founder => made(item.sort.done(asked_verb, facts[0].shared)),
            Asked::Started => say("record_started", &deeds(&facts)),
            Asked::Author => made(if item.sort.is_written() { Sort::Written.name() } else { item.sort.did(false) }),
            Asked::Wrote => say("record_wrote", &list),
            Asked::Capital if facts.len() > 1 => say("record_capitals", &list),
            Asked::Capital => say("record_capital", &list),
            Asked::CapitalOf => {
                let (past, now): (Vec<&Fact>, Vec<&Fact>) = facts.iter().partition(|f| f.was);
                if past.is_empty() || now.is_empty() {
                    say("record_capital_of", &list)
                } else {
                    self.templates.say("record_capital_of_both", &[("x", &x), ("y", &named(now.into_iter())), ("z", &named(past.into_iter()))])
                }
            }
            Asked::People => match first.split_once(';') {
                Some((n, year)) => self.templates.say("record_people", &[("x", &x), ("n", &grouped(n)), ("y", year)]),
                None => self.templates.say("record_people_undated", &[("x", &x), ("n", &grouped(first))]),
            },
            Asked::In => {
                let (areas, wider): (Vec<&Fact>, Vec<&Fact>) = facts.iter().partition(|f| is_area(f));
                let around = areas.iter().map(|f| with_the(&f.value)).collect::<Vec<_>>().join(", ");
                let wider = named(wider.into_iter());
                let name = if asks_event(line) { "record_event" } else if ["Islands", "Mountains", "Alps", "Andes"].iter().any(|m| item.name.ends_with(m)) { "record_are_in" } else { "record_in" };
                say(name, &[around, wider].into_iter().filter(|p| !p.is_empty()).collect::<Vec<_>>().join(", "))
            }
        }
    }
}
