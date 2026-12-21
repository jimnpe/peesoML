//! The held-out split and the sensitive-topic filter. A subject can be held out when at most
//! [`MAX_MENTIONS`] pairs name it as one of their concepts or say it (holding out "water" would take
//! every pair that mentions water out of training); of those, 1 in 10 by hash is held out.
//! Every training pair that mentions a held-out subject anywhere (as subject, object, parent
//! or in its sentence) is dropped, so held-out subjects never appear in training at all.
//! Frames without a subject (greetings, thanks) split by their sentence and are never dropped
//! for a word they share with a held-out subject.

use std::collections::HashSet;

use crate::Pair;
use crate::phrasing::fnv;

/// One in `HELD_OUT` subjects is held out.
pub const HELD_OUT: u64 = 10;

/// Subjects named by more pairs than this always stay in training.
pub const MAX_MENTIONS: usize = 30;

pub fn words(s: &str) -> Vec<String> {
    s.to_lowercase().split(|c: char| !c.is_alphanumeric() && c != '-').filter(|w| !w.is_empty()).map(str::to_string).collect()
}

pub fn subject_key(p: &Pair) -> String {
    p.frame.subject.as_ref().map_or_else(|| format!("text:{}", p.text.to_lowercase()), |s| s.name.to_lowercase())
}

pub fn held_out(key: &str) -> bool {
    fnv(key).is_multiple_of(HELD_OUT)
}

/// Whether `text` contains `phrase` as whole words.
pub fn contains_phrase(text: &[String], phrase: &[String]) -> bool {
    !phrase.is_empty() && text.windows(phrase.len()).any(|w| w == phrase)
}

/// A pair touches a sensitive topic when its sentence or any of its concepts has a word from
/// the list (`data/converse/sensitive.txt`). Such replies are never phrased by the conversational engine, so it
/// is not trained on them either.
pub fn sensitive(p: &Pair, list: &[Vec<String>]) -> bool {
    let mut text = words(&p.text);
    for c in p.frame.concepts() {
        text.extend(words(c));
    }
    list.iter().any(|w| contains_phrase(&text, w))
}

pub fn parse_list(text: &str) -> Vec<Vec<String>> {
    text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')).map(words).collect()
}

/// Splits pairs into (train, held-out, dropped from train because they mention a held-out
/// subject).
pub fn split(pairs: Vec<Pair>) -> (Vec<Pair>, Vec<Pair>, usize) {
    // Mentions: pairs naming the subject as a concept or saying it (1- to 3-word n-grams).
    let mut mentions: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    for p in &pairs {
        let mut set: HashSet<String> = p.frame.concepts().iter().map(|c| words(c).join(" ")).collect();
        let w = words(&p.text);
        for n in 1..=3 {
            set.extend(w.windows(n).map(|g| g.join(" ")));
        }
        for c in set {
            *mentions.entry(c).or_default() += 1;
        }
    }
    let rare = |k: &str| k.starts_with("text:") || mentions.get(&words(k).join(" ")).is_none_or(|&n| n <= MAX_MENTIONS);
    let (held, train): (Vec<Pair>, Vec<Pair>) = pairs.into_iter().partition(|p| {
        let k = subject_key(p);
        rare(&k) && held_out(&k)
    });
    let names: HashSet<Vec<String>> = held.iter().filter_map(|p| p.frame.subject.as_ref()).map(|s| words(&s.name)).filter(|w| !w.is_empty()).collect();
    let by_len: Vec<Vec<String>> = names.into_iter().collect();
    let before = train.len();
    let train: Vec<Pair> = train
        .into_iter()
        .filter(|p| {
            // Replies without facts (greetings, thanks, clarifying questions) name no concept
            // of the memory's: their words are not held-out subjects.
            if p.frame.subject.is_none() {
                return true;
            }
            let mut text = words(&p.text);
            for c in p.frame.concepts() {
                text.push("|".into());
                text.extend(words(c));
            }
            !by_len.iter().any(|n| contains_phrase(&text, n))
        })
        .collect();
    let dropped = before - train.len();
    (train, held, dropped)
}

/// Pairs a subject needs as a frame's subject in training to count as common.
pub const COMMON_SUBJECT: usize = 20;

/// One in this many facts of a common subject is held out as an unseen combination.
pub const COMBO_HELD_OUT: u64 = 10;

/// The second held-out set: new combinations for common subjects. For subjects that are the
/// subject of at least [`COMMON_SUBJECT`] training pairs, 1 in [`COMBO_HELD_OUT`] of their
/// (relation, first object) facts is held out; every training pair that links the same subject
/// and object (any relation, either way round) is dropped. A combination is kept only when its
/// subject and its object both still appear in training. Returns (train, combos, dropped).
pub fn split_combos(train: Vec<Pair>) -> (Vec<Pair>, Vec<Pair>, usize) {
    let low = |s: &str| s.to_lowercase();
    let mut as_subject: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    for p in &train {
        if let Some(s) = &p.frame.subject {
            *as_subject.entry(low(&s.name)).or_default() += 1;
        }
    }
    let pick = |p: &Pair| -> Option<(String, String)> {
        let s = low(&p.frame.subject.as_ref()?.name);
        let o = low(&p.frame.objects.first()?.name);
        let r = p.frame.relation.as_deref()?;
        (as_subject.get(&s).is_some_and(|&n| n >= COMMON_SUBJECT) && fnv(&format!("{s}|{r}|{o}")).is_multiple_of(COMBO_HELD_OUT)).then_some((s, o))
    };
    let (combos, rest): (Vec<Pair>, Vec<Pair>) = train.into_iter().partition(|p| pick(p).is_some());
    let links: HashSet<(String, String)> = combos.iter().filter_map(&pick).flat_map(|(s, o)| [(s.clone(), o.clone()), (o, s)]).collect();
    let linked = |p: &Pair| -> bool {
        let Some(s) = p.frame.subject.as_ref().map(|s| low(&s.name)) else { return false };
        p.frame.concepts().iter().any(|c| links.contains(&(s.clone(), low(c))))
    };
    let before = rest.len();
    let train: Vec<Pair> = rest.into_iter().filter(|p| !linked(p)).collect();
    let dropped = before - train.len();
    let seen: HashSet<String> = train.iter().flat_map(|p| p.frame.concepts().into_iter().map(low)).collect();
    let combos = combos.into_iter().filter(|p| pick(p).is_some_and(|(s, o)| seen.contains(&s) && seen.contains(&o))).collect();
    (train, combos, dropped)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frame::{Entity, Frame, ReplyType};

    fn pair(subject: &str, text: &str) -> Pair {
        let mut f = Frame::social(ReplyType::Answer);
        f.subject = Some(Entity { name: subject.into(), sense: None });
        Pair { source: "t".into(), licence: "x".into(), attribution: None, frame: f, text: text.into(), template: None }
    }

    #[test]
    fn held_out_subjects_never_reach_training() {
        let held = (0..200).map(|i| format!("thing{i}")).find(|k| held_out(k)).unwrap();
        let kept = (0..200).map(|i| format!("thing{i}")).find(|k| !held_out(k)).unwrap();
        let pairs = vec![pair(&held, "A."), pair(&kept, &format!("{kept} is like {held}.")), pair(&kept, "B.")];
        let (train, test, dropped) = split(pairs);
        assert_eq!((train.len(), test.len(), dropped), (1, 1, 1));
        let list = parse_list("# x\nself harm\n");
        assert!(sensitive(&pair("a", "Self-harm is bad."), &list) || sensitive(&pair("a", "self harm"), &list));
    }
}
