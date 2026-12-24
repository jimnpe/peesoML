//! Which of a word's senses to say first.
//!
//! The dictionary's order leads. Checked on 748 nouns whose main sense is known from use counts,
//! the facts known about a word pick that sense in 45% of cases, against 30% by chance: enough
//! to break ties where nothing was counted, not enough to overrule a clear count.

use std::collections::{HashMap, HashSet};

use dictionary::Sense;

use crate::sense_pool::content_words;

/// Below this many uses in tagged text, the count says little about which sense people mean.
const FEW: u32 = 5;
/// A sense used at least this share as often as the first may still be the one people mean.
const CLOSE: f32 = 0.5;
/// How much better than the first a sense must fit the facts known about the word: when no use
/// was counted, when a few were, and when the counts are close.
const MARGIN: [f32; 3] = [1.0, 3.0, 1.5];
/// Words of so many definitions that sharing one says nothing.
const COMMON: [&str; 24] = [
    "person", "people", "someone", "something", "place", "part", "act", "state", "quality", "group", "made", "make", "large", "small", "having", "other", "especially", "usually", "more", "than", "one", "work", "time", "way",
];

/// What the facts known about a word say, in any of its senses.
#[derive(Default)]
pub(crate) struct Around {
    /// How often each content word comes up; more for what it is or is the same as.
    pub words: HashMap<String, f32>,
    /// What it is a kind of (last word), with the support for it.
    pub kinds: HashMap<String, f32>,
}

/// The word a definition is built on: "embankment" in "an embankment that is built …".
fn head(definition: &str) -> Option<String> {
    let start = definition.strip_prefix('(').and_then(|d| d.split_once(") ")).map_or(definition, |(_, rest)| rest);
    let end = [";", ",", " (", " that ", " which ", " who ", " of ", " for ", " with ", " in ", " to ", " on ", " by "].iter().filter_map(|e| start.find(e)).min();
    content_words(&start[..end.unwrap_or(start.len())]).pop()
}

impl Around {
    fn fits(&self, s: &Sense) -> f32 {
        let words: HashSet<String> = content_words(&s.definition).into_iter().collect();
        let shared: f32 = words.iter().filter(|w| !COMMON.contains(&w.as_str())).filter_map(|w| self.words.get(w)).map(|n| n.ln_1p()).sum();
        shared + head(&s.definition).and_then(|h| self.kinds.get(&h)).map_or(0.0, |n| n.ln_1p())
    }
}

/// The conversation's own words: the question's, and those of the last few replies.
#[derive(Default)]
pub(crate) struct Context {
    pub asked: HashSet<String>,
    pub recent: HashSet<String>,
    /// What the facts of an answer say it is: a sense that shares a word with them goes first.
    pub known: HashSet<String>,
}

impl Context {
    /// How strongly they point to this sense: one word of the question will do, but two of the
    /// earlier replies, which may have been about something else.
    fn points_to(&self, s: &Sense) -> f32 {
        let words: HashSet<String> = content_words(&s.definition).into_iter().filter(|w| !COMMON.contains(&w.as_str())).collect();
        let (asked, recent) = (words.intersection(&self.asked).count(), words.intersection(&self.recent).count());
        (2 * asked + if recent > 1 { recent } else { 0 }) as f32
    }
}

/// Defined by its own family ("percolate": the product of percolation).
fn circular(s: &Sense) -> bool {
    let word = s.word.to_lowercase();
    word.len() > 5 && word.get(..6).is_some_and(|stem| content_words(&s.definition).iter().any(|w| w.starts_with(stem)))
}

/// The senses with the one to say first in front: a thing when asked what something is, and then
/// the sense the conversation's own words point to (`context`); else the dictionary's first,
/// unless its use counts can't tell and another sense fits the facts known about the word better.
/// `one`: asked for as "a wug", which "the language of the wugs" is not.
pub(crate) fn order(mut senses: Vec<Sense>, thing: bool, one: bool, context: &Context, around: impl FnOnce() -> Around) -> Vec<Sense> {
    if senses.iter().all(|s| s.uses == 0) {
        senses.sort_by_key(circular);
    }
    let Some(kind) = senses.iter().find(|s| thing && s.pos == "noun").or(senses.first()).map(|s| s.pos.clone()) else { return senses };
    senses.sort_by_key(|s| s.pos != kind);
    let same = &senses[..senses.iter().filter(|s| s.pos == kind).count()];
    // The earliest of the best, so that a tie keeps the dictionary's order.
    let best = |scores: Vec<f32>| scores.into_iter().enumerate().fold((0, 0.0), |b, x| if x.1 > b.1 { x } else { b });
    let agrees = |s: &Sense| content_words(&s.definition).iter().any(|w| context.known.contains(w));
    // A clear count is better evidence than a shared word.
    let some_agree = same[0].uses < FEW && same.iter().any(agrees);
    let may = |s: &Sense| !some_agree || agrees(s);
    let (mut chosen, evidence) = best(same.iter().map(|s| if may(s) { context.points_to(s) } else { 0.0 }).collect());
    // The dictionary's first of those left.
    let lead = same.iter().position(may).unwrap_or(0);
    let first = same[lead].uses;
    let open = |s: &Sense| may(s) && (first < FEW || s.uses as f32 >= CLOSE * first as f32);
    let counts = |s: &Sense| !(one && first < FEW && s.definition.starts_with("the ")) || same.iter().all(|s| s.definition.starts_with("the "));
    if evidence == 0.0 {
        chosen = lead;
    }
    if evidence == 0.0 && same.iter().filter(|s| open(s)).count() > 1 {
        let around = around();
        let scores: Vec<f32> = same.iter().map(|s| if open(s) && counts(s) { 0.01 + around.fits(s) } else { 0.0 }).collect();
        let margin = MARGIN[if first == 0 { 0 } else if first < FEW { 1 } else { 2 }];
        let own = scores[lead];
        let (i, score) = best(scores);
        chosen = if score > margin * own { i } else { lead };
    }
    let first = senses.remove(chosen);
    senses.insert(0, first);
    senses
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(words: &[&str]) -> HashSet<String> {
        words.iter().map(|w| w.to_string()).collect()
    }

    #[test]
    fn the_sense_people_mean_comes_first() {
        let s = |pos: &str, uses, d: &str| Sense { word: "wug".into(), pos: pos.into(), uses, definition: d.into() };
        let facts = |words: &[&str]| Around { words: words.iter().map(|w| (w.to_string(), 1.0)).collect(), ..Around::default() };
        let first = |all: &[Sense], thing, context: &[&str], around: &[&str]| order(all.to_vec(), thing, false, &Context { asked: set(context), recent: set(&[]), ..Context::default() }, || facts(around))[0].definition.clone();
        let all = [s("verb", 30, "to sing"), s("noun", 20, "a bird"), s("noun", 1, "a hat of wool"), s("noun", 15, "a boat")];
        assert_eq!(first(&all, false, &[], &[]), "to sing");
        assert_eq!(first(&all, true, &[], &[]), "a bird");
        assert_eq!(first(&all, true, &[], &["wool", "hat"]), "a bird", "the hat is rare");
        assert_eq!(first(&all, true, &[], &["boat"]), "a boat", "nearly as common");
        assert_eq!(first(&all, true, &["wool"], &["boat"]), "a hat of wool", "the conversation decides");
        let unknown = [s("noun", 0, "a party"), s("noun", 0, "a pier"), s("noun", 0, "a wall by a river")];
        assert_eq!(first(&unknown, true, &[], &[]), "a party");
        assert_eq!(first(&unknown, true, &[], &["river", "wall"]), "a wall by a river");
        let kind = Around { kinds: [("pier".to_string(), 2.0)].into(), ..Around::default() };
        assert_eq!(order(unknown.to_vec(), true, false, &Context::default(), || kind)[0].definition, "a pier");
        let people = [s("noun", 0, "the language of the wugs"), s("noun", 0, "a member of the Wug people")];
        assert_eq!(order(people.to_vec(), true, true, &Context::default(), Around::default)[0].definition, "a member of the Wug people", "asked for as one");
        assert_eq!(order(people.to_vec(), true, false, &Context::default(), Around::default)[0].definition, "the language of the wugs");
        let earlier = |w: &[&str]| order(all.to_vec(), true, false, &Context { asked: set(&[]), recent: set(w), ..Context::default() }, Around::default)[0].definition.clone();
        assert_eq!((earlier(&["wool"]).as_str(), earlier(&["wool", "hat"]).as_str()), ("a bird", "a hat of wool"), "one earlier word is not enough");
        let known = Context { known: set(&["hat"]), ..Context::default() };
        assert_eq!(order(all.to_vec(), true, false, &known, Around::default)[0].definition, "a bird", "the count is clear");
        let known = Context { known: set(&["pier"]), ..Context::default() };
        assert_eq!(order(unknown.to_vec(), true, false, &known, Around::default)[0].definition, "a pier", "what the facts say it is");
        let own = [Sense { word: "percolate".into(), ..s("noun", 0, "the product of percolation") }, Sense { word: "percolate".into(), ..s("verb", 0, "to pass through") }];
        assert_eq!(order(own.to_vec(), false, false, &Context::default(), Around::default)[0].definition, "to pass through");
        assert!(order(Vec::new(), true, false, &Context::default(), Around::default).is_empty());
    }
}
