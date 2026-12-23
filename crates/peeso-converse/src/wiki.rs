//! Simple English Wikipedia lead pairs: the existing lead-sentence extractor
//! (`online::lead`) reads each article's first sentences, and a pair is kept only when the
//! extracted fact accounts for the whole sentence: an optional article, the page's subject,
//! the cue ("is a", "is used for", "needs", "can cause"), the object, and nothing after it.
//! Bracketed asides (pronunciations, dates) are taken out of the sentence first. So every
//! word of the kept sentence is either the fact or a function word.

use std::collections::{BTreeMap, HashMap};
use std::io::{self, BufReader};
use std::path::Path;
use std::process::{Command, Stdio};

use online::lead::{lead, lead_facts};
use online::patterns::tokens;
use storage_mmap::Relation;

use crate::frame::{Entity, Frame, Object, Question, ReplyType};
use crate::{Pair, wikitext};

/// A sentence aligned with its single fact.
#[derive(Clone, Debug, PartialEq)]
pub struct LeadPair {
    pub frame: Frame,
    pub sentence: String,
}

/// The page title with any bracketed disambiguation removed, case kept.
pub fn subject(title: &str) -> String {
    let base = title.split(" (").next().unwrap_or(title);
    base.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The sentence without bracketed asides, one space between words.
pub fn without_asides(s: &str) -> String {
    let mut out = String::new();
    let mut depth = 0usize;
    for c in s.chars() {
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' => depth = depth.saturating_sub(1),
            _ if depth == 0 => out.push(c),
            _ => {}
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ").replace(" ,", ",").replace(" .", ".")
}

fn cue_len(t: &[String], i: usize, r: Relation) -> Option<usize> {
    let w = |k: usize| t.get(i + k).map(|s| s.to_lowercase()).unwrap_or_default();
    match r {
        Relation::IsA if matches!(w(0).as_str(), "is" | "are") && matches!(w(1).as_str(), "a" | "an") => Some(2),
        Relation::UsedFor if matches!(w(0).as_str(), "is" | "are") && w(1) == "used" && matches!(w(2).as_str(), "for" | "to") => Some(3),
        Relation::HasPrerequisite if matches!(w(0).as_str(), "requires" | "needs" | "require" | "need") => Some(1),
        Relation::Causes if w(0) == "can" && w(1) == "cause" => Some(2),
        _ => None,
    }
}

fn question(r: Relation) -> Question {
    match r {
        Relation::UsedFor => Question::UsedFor,
        Relation::Causes => Question::Effects,
        _ => Question::WhatIs,
    }
}

/// The pair for one lead sentence, if its single fact covers all of it.
pub fn full_match(title: &str, sentence: &str) -> Option<LeadPair> {
    let subj = subject(title);
    let s = without_asides(sentence);
    let facts = lead_facts(&s);
    let [fact] = facts.as_slice() else { return None };
    let t = tokens(&s);
    let st = tokens(&subj);
    let mut i = usize::from(t.first().is_some_and(|w| matches!(w.to_lowercase().as_str(), "a" | "an" | "the")));
    if t.len() < i + st.len() || !t[i..i + st.len()].iter().zip(&st).all(|(a, b)| a.eq_ignore_ascii_case(b)) {
        return None;
    }
    i += st.len();
    i += cue_len(&t, i, fact.relation)?;
    if t.get(i).is_some_and(|w| matches!(w.to_lowercase().as_str(), "a" | "an" | "the")) {
        i += 1;
    }
    let rest = &t[i..];
    let end = rest.iter().position(|w| !w.chars().next().is_some_and(char::is_alphanumeric)).unwrap_or(rest.len());
    if end == 0 || !rest[end..].iter().all(|w| matches!(w.as_str(), "." | "!")) || rest.len() - end > 1 {
        return None;
    }
    let object = rest[..end].join(" ");
    if !object.eq_ignore_ascii_case(&fact.object) {
        return None;
    }
    let mut f = Frame::social(ReplyType::Answer);
    f.question = question(fact.relation);
    f.subject = Some(Entity { name: subj, sense: None });
    f.relation = Some(fact.relation.name().to_string());
    f.objects = vec![Object { name: object, relation: None, via: None, via_relation: None, label: None }];
    let sentence = if s.ends_with(['.', '!']) { s } else { format!("{s}.") };
    Some(LeadPair { frame: f, sentence })
}

/// Every kept pair of one article (from its first two lead sentences).
pub fn pairs(title: &str, lead_text: &str) -> Vec<LeadPair> {
    lead(lead_text).iter().filter_map(|s| full_match(title, s)).collect()
}

/// Simple English Wikipedia pairs, read from the dump through `bzcat`.
pub fn dump_pairs(path: &Path, licence: &str, stats: &mut BTreeMap<String, u64>) -> io::Result<Vec<Pair>> {
    let mut child = Command::new("bzcat").arg(path).stdout(Stdio::piped()).spawn()?;
    let stdout = child.stdout.take().ok_or_else(|| io::Error::other("bzcat: no stdout"))?;
    let mut out: Vec<Pair> = Vec::new();
    let (mut per_object, mut per_tail): (HashMap<String, u32>, HashMap<String, u32>) = (HashMap::new(), HashMap::new());
    let mut articles = 0u64;
    let pages = wikitext::articles(BufReader::new(stdout), |art| {
        articles += 1;
        for p in pairs(&art.title, &art.lead) {
            *stats.entry("simplewiki: fully matched sentences".into()).or_default() += 1;
            let obj = p.frame.objects[0].name.to_lowercase();
            let tail = obj.split(' ').rev().take(2).collect::<Vec<_>>().join(" ");
            let (a, b) = (per_object.entry(obj).or_default(), per_tail.entry(tail).or_default());
            *a += 1;
            *b += 1;
            // Stubs like "X is a commune in …" would otherwise flood the set.
            if *a > 20 || *b > 200 {
                continue;
            }
            let url = format!("https://simple.wikipedia.org/wiki/{}", art.title.replace(' ', "_"));
            out.push(Pair { source: "simplewiki".into(), licence: licence.into(), attribution: Some(format!("\"{}\", Simple English Wikipedia, {url}", art.title)), frame: p.frame, text: p.sentence, template: None });
        }
    })?;
    child.wait()?;
    stats.insert("simplewiki: pages in dump".into(), pages);
    stats.insert("simplewiki: articles read".into(), articles);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_only_fully_matched_sentences() {
        let p = full_match("Firewall (computing)", "A firewall (also called a packet filter) is a network security system.").unwrap();
        assert_eq!(p.sentence, "A firewall is a network security system.");
        assert_eq!(p.frame.objects[0].name, "network security system");
        assert_eq!(p.frame.subject.as_ref().unwrap().name, "Firewall");
        assert!(full_match("Firewall", "A firewall is a system that blocks traffic.").is_none(), "extra clause");
        assert!(full_match("Firewall", "It is a system.").is_none(), "subject is not the title");
        assert!(full_match("Paris", "Paris is a city in France, and it is big.").is_none());
        assert_eq!(full_match("Paris", "Paris is the capital city of France.").map(|p| p.sentence), None, "no cue");
        let p = full_match("Paris", "Paris is a city in France.").unwrap();
        assert_eq!(p.frame.objects[0].name, "city in France");
    }
}
