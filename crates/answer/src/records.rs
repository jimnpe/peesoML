//! Questions a record answers: born, founded, wrote, capital, population, where a place is (see
//! the `almanac` crate). Asked by name, so nothing is ranked or guessed: the best known item of
//! that name that has the fact, or nothing. Two about as well known are both told.

#[path = "records_sense.rs"]
mod sense;

use almanac::{Item, Prop, key};
use storage_mmap::Relation;
use understand::question::{Kind, Question};
use understand::records::{self, Asked};
use understand::text::normalise;

use crate::fact::Fact;
use sense::{is_other, meant_first};
use crate::templates::capitalise;
use crate::{Answerer, Credit, Intent, Reply, Tier};

/// An item is meant only when it is at least this share as well known as the best known one of
/// that name ("who wrote the book" is not about a little-known novel called "Book").
const LEAST_KNOWN: f32 = 0.25;
/// A second item is told too from this share of the first one's.
const ALSO: f32 = 0.5;
/// Really called that and this close to one that only has it as another name: that one is meant.
const CLOSE: f32 = 0.75;
const POINTERS: [&str; 10] = ["it", "he", "she", "they", "him", "her", "them", "that", "this", "there"];
const SAME_FOR: [&str; 5] = ["what about ", "how about ", "and what about ", "and how about ", "and "];
pub(crate) fn prop(asked: Asked) -> Prop {
    match asked {
        Asked::Born => Prop::Born,
        Asked::Died => Prop::Died,
        Asked::BornIn => Prop::BornIn,
        Asked::Founded => Prop::Founded,
        Asked::Founder => Prop::Founder,
        Asked::Started => Prop::Started,
        Asked::Author => Prop::Author,
        Asked::Wrote => Prop::Wrote,
        Asked::Capital => Prop::Capital,
        Asked::CapitalOf => Prop::CapitalOf,
        Asked::People => Prop::People,
        Asked::In => Prop::In,
    }
}

/// Two letters are a code for too many things ("az", "ca"); these are said for a country or union.
const SHORT: [&str; 4] = ["uk", "us", "eu", "un"];
/// "Where are lakes located?" is not about a state called Lakes, less known than this.
const KNOWN_WORD: u32 = 100;

/// "What about Zorbia?"
pub(crate) fn again(line: &str) -> bool {
    let t = normalise(line);
    SAME_FOR.iter().any(|s| t.strip_prefix(s).is_some_and(|x| !x.is_empty()))
}

/// Whether the line has the name's first word with a capital ("Where is Mali?").
fn as_a_name(line: &str, name: &str) -> bool {
    let first = name.split(' ').find(|w| *w != "the").unwrap_or("");
    line.split(|c: char| !c.is_alphanumeric()).any(|w| w.chars().next().is_some_and(char::is_uppercase) && w.to_lowercase() == first)
}

/// Asked where something took place, not where it stands.
pub(crate) fn asks_event(line: &str) -> bool {
    [" take place", " happen", " held", " fought"].iter().any(|v| normalise(line).contains(v))
}

/// "What county is wug in?" is answered by a county, "what state" or "province" by any area, and
/// neither by the country alone. Nor is where something took place: Wikidata names one country
/// for a world war, and a film's own country.
fn answers_area(line: &str, item: &Item) -> bool {
    let t = normalise(line);
    let asked = |a: &str| ["what", "which"].iter().any(|w| t.contains(&format!("{w} {a} ")));
    if asked("continent") && !item.of(Prop::In).iter().any(|f| f.source.starts_with("P30 ")) {
        return false;
    }
    let areas: Vec<_> = item.of(Prop::In).into_iter().filter(|f| is_area(f)).collect();
    (!asked("county") || areas.iter().any(|f| f.value.contains("County"))) && (!(asked("state") || asked("province") || asks_event(line)) || !areas.is_empty())
}

pub(crate) fn is_area(f: &almanac::Fact) -> bool {
    ["P131", "P159", "P115", "P276"].iter().any(|p| f.source.starts_with(p))
}

impl Answerer {
    /// The answer from a record, when `line` asks for one. `last`: what the turn before asked a
    /// record for. `plain_where`: also take "where is wug", which may be about a common thing.
    pub(crate) fn recorded(&mut self, line: &str, last: Option<Asked>, plain_where: bool) -> Option<Reply> {
        if self.knowledge.almanacs.is_empty() {
            return None;
        }
        let same = |asked| {
            let t = normalise(line);
            SAME_FOR.iter().find_map(|s| t.strip_prefix(s)).filter(|x| records::read(x).is_none()).map(|x| (asked, x.to_string()))
        };
        let (asked, mut name) = records::read(line).or_else(|| same(last?))?;
        if asked == Asked::In && !plain_where && normalise(line).contains("where ") && !as_a_name(line, &name) {
            return None;
        }
        if POINTERS.contains(&name.as_str()) {
            name = self.history.last()?.x.clone();
        }
        // What the user said about someone of that name comes first.
        if self.net.find(&name).is_some() || self.personal.best(line).is_some_and(|(_, score)| score >= self.cfg.recall) {
            return None;
        }
        let (items, credit) = self.knowledge.almanacs.iter().find_map(|a| Some((self.meant(self.sayable(self.senses(a, &name, asked, line)), prop(asked)), &a.credit)).filter(|f| !f.0.is_empty()))?;
        if asked == Asked::In && (!answers_area(line, &items[0]) || name.len() == 2 && !SHORT.contains(&name.as_str()) || self.is_a_word(line, &name, &items[0])) {
            return None;
        }
        // "The capital of which country?" isn't answered by a province alone, nor "state" by a district.
        let sort = ["country", "state", "province", "region"].into_iter().find(|w| ["which", "what"].iter().any(|q| normalise(line).contains(&format!("{q} {w}"))));
        let fits = |f: &&almanac::Fact, sort: &str| self.knowledge.almanacs.iter().any(|a| a.find(&f.value).first().is_some_and(|(_, i)| i.kind.split(' ').any(|w| w == sort)));
        if let (Asked::CapitalOf, Some(sort)) = (asked, sort)
            && !items[0].of(Prop::CapitalOf).iter().any(|f| fits(f, sort))
        {
            return None;
        }
        let credit = credit.clone();
        // "The Eiffel Tower", when that is how it was asked for.
        let the = |i: &Item| normalise(line).contains(&format!("the {}", name.trim_start_matches("the "))) && key(&name) == key(&i.name);
        let several = items.len() > 1;
        let said: Vec<String> = items.iter().enumerate().map(|(n, i)| self.told_of(i, asked, line, the(i), items.get(1 - n).filter(|_| several))).collect();
        let mut text = said.join(" ");
        if several {
            text = format!("{} {text}", self.templates.say("record_several", &[]));
        }
        let facts: Vec<Fact> = items.iter().flat_map(|i| i.of(prop(asked)).into_iter().map(|f| fact(i, f, &credit, &text)).collect::<Vec<_>>()).collect();
        self.last = Credit::Sources(facts.iter().flat_map(|f| f.credits.clone()).collect());
        self.last_facts = facts.clone();
        self.history.push(Question::new(Kind::What, &items[0].name, ""));
        self.record = Some(asked);
        self.told_for = Some((items.iter().map(|i| i.name.clone()).collect(), asked));
        Some(Reply { text, facts, intent: Intent::Worked, tier: Tier::Plain })
    }

    /// Whether the name is an ordinary word, written like one, and the item a little known one;
    /// or a people ("where are the Celts now?"), and not a town or club called after them.
    fn is_a_word(&self, line: &str, name: &str, item: &Item) -> bool {
        let name = name.trim_start_matches("the ");
        let one = name.strip_suffix('s').unwrap_or(name);
        let senses: Vec<dictionary::Sense> = self.knowledge.dictionaries.iter().flat_map(|d| [name, one].map(|n| d.senses(n))).flatten().collect();
        let a_people = |s: &dictionary::Sense| self.knowledge.fairness.as_ref().is_some_and(|c| fairness::wording::people(&c.groups, one, &s.definition));
        if normalise(line).contains(" are the ") && (self.knowledge.group(name) || senses.iter().any(a_people)) {
            return true;
        }
        let written = |s: &dictionary::Sense| s.word.chars().all(char::is_lowercase);
        item.links < KNOWN_WORD && !name.contains(' ') && !as_a_name(line, name) && senses.iter().any(written)
    }

    /// Everything of that name, without what a better known people or place comes before.
    fn senses(&self, a: &almanac::Almanac, name: &str, asked: Asked, line: &str) -> Vec<(u32, Item)> {
        let mut found = a.find(name);
        let other = name.strip_suffix('s').map_or_else(|| format!("{name}s"), str::to_string);
        if asked == Asked::In {
            found.retain(|(_, i)| !is_other(i, name, line, |n| !a.find(n).is_empty()));
        }
        meant_first(&mut found, &a.find(&other), name, asked, line);
        found
    }

    /// Without what is on the "never say" list.
    fn sayable(&self, found: Vec<(u32, Item)>) -> Vec<(u32, Item)> {
        found.into_iter().filter_map(|(w, i)| Some((w, self.never.keep(i)?))).collect()
    }

    /// The items meant, at most two: those that have the fact, well known enough, and not flagged.
    fn meant(&self, found: Vec<(u32, Item)>, prop: Prop) -> Vec<Item> {
        let Some(top) = found.first().map(|f| f.0 as f32) else { return Vec::new() };
        let free = |i: &Item, value: &str| self.knowledge.fairness.as_ref().is_none_or(|c| {
            let a = c.assess(&i.name.to_lowercase(), Relation::RelatedTo, &value.to_lowercase(), true);
            a.released || a.quarantine.is_none()
        });
        let mut with = found.into_iter().filter(|(_, i)| {
            let facts = i.of(prop);
            !facts.is_empty() && facts.iter().all(|f| free(i, &f.value))
        });
        let Some((known, first)) = with.next().filter(|(w, _)| *w as f32 >= LEAST_KNOWN * top) else { return Vec::new() };
        let values = |i: &Item| i.of(prop).iter().map(|f| f.value.clone()).collect::<Vec<_>>();
        // A book and its series have the same author, give or take one.
        let same = |a: &[String], b: &[String]| a.iter().all(|v| b.contains(v)) || b.iter().all(|v| a.contains(v));
        // "The White House" is the one called that, not also Casablanca, whose other name it is.
        let called_so = |w: u32, i: &Item| w > i.links;
        let second = with.next().filter(|(w, i)| *w as f32 >= ALSO * known as f32 && (called_so(*w, i) || !called_so(known, &first)) && (!same(&values(i), &values(&first)) || called_so(*w, i) && !called_so(known, &first) && *w as f32 >= CLOSE * known as f32));
        match second {
            // Two as well known, and only one is really called that: the Green River, not the
            // Colorado River, which had that name once.
            Some((w, i)) if called_so(w, &i) && !called_so(known, &first) => vec![i],
            second => std::iter::once(first).chain(second.map(|s| s.1)).collect(),
        }
    }
}

fn fact(item: &Item, f: &almanac::Fact, credit: &str, text: &str) -> Fact {
    Fact {
        from: capitalise(&item.name), relation: Relation::RelatedTo, to: f.value.clone(), incoming: false, weight: 2.0, sources: 1,
        credits: vec![format!("{credit}: {} {}", item.id, f.source)], text: Some(text.to_string()), matched: 1.0, sense: 0, ids: (0, 0),
    }
}
