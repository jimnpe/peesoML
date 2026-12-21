//! ConceptNet's own surface text ("[[a microwave]] is used for [[heating food]]"), read in one
//! streaming pass over the assertions dump. It gives two things:
//!
//! - **Articles**: how people wrote each concept ("a dog", "an apple", bare "water"), so the
//!   generated phrasings can say "A firewall is …" for count nouns and "Water is …" for others.
//! - **Surface pairs**: one-fact frames with the crowd's own sentence, kept only when both
//!   bracketed spans are exactly the two concepts (an article aside) and the assertion has
//!   weight ≥ 1.0, the answering image's cut-off.

use std::collections::HashMap;
use std::io::{self, BufRead};

use serde_json::Value;

use crate::Pair;
use crate::frame::{Entity, Frame, Object, Question, ReplyType};

/// How a concept was written in brackets: with "a", with "an", or bare.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ArticleCounts {
    pub a: u32,
    pub an: u32,
    pub bare: u32,
    /// Spans written with a capital letter, and all in lower case.
    pub caps: u32,
    pub lower: u32,
}

pub type Articles = HashMap<String, ArticleCounts>;

/// How writers wrote a name when most of them used capitals ("strasbourg" → "Strasbourg").
pub type Cased = HashMap<String, String>;

/// Relations whose surface sentences show how writers use articles ("[[a dog]] is [[an
/// animal]]"). The others ("[[x]] is a synonym of [[y]]", "related to") write every concept
/// bare, so they say nothing about articles and are not counted.
pub const ARTICLE_RELATIONS: [&str; 14] = [
    "IsA", "UsedFor", "CapableOf", "AtLocation", "PartOf", "HasA", "HasProperty", "Causes", "HasPrerequisite",
    "MadeOf", "ReceivesAction", "Desires", "CreatedBy", "LocatedNear",
];

/// The article to put before `name`: `Some("a")`/`Some("an")` when at least a quarter of the
/// writers used one, `Some("")` when at least 3 wrote it and none used one, `None` when there
/// is too little to tell.
pub fn article(articles: &Articles, name: &str) -> Option<&'static str> {
    let c = articles.get(name)?;
    let with = c.a + c.an;
    if with > 0 && with * 3 >= c.bare {
        Some(if c.an > c.a { "an" } else { "a" })
    } else if with == 0 && c.bare >= 3 {
        Some("")
    } else {
        None
    }
}

/// A one-fact pair read from ConceptNet surface text.
#[derive(Clone, Debug, PartialEq)]
pub struct SurfacePair {
    pub start: String,
    pub relation: String,
    pub end: String,
    pub sentence: String,
    pub dataset: String,
    pub license: String,
}

/// "/c/en/heat_food/v" → "heat food".
fn concept(uri: &str) -> Option<String> {
    let rest = uri.strip_prefix("/c/en/")?;
    Some(rest.split('/').next()?.replace('_', " "))
}

/// The text inside the `[[...]]` spans (lower case, as written), with any leading article
/// split off.
fn spans(text: &str) -> Vec<(String, Option<&'static str>, String)> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(open) = rest.find("[[") {
        let Some(close) = rest[open..].find("]]") else { break };
        let raw = rest[open + 2..open + close].trim();
        let (art, written) = match raw.split_once(' ') {
            Some((a, n)) if a.eq_ignore_ascii_case("a") => (Some("a"), n),
            Some((a, n)) if a.eq_ignore_ascii_case("an") => (Some("an"), n),
            Some((a, n)) if a.eq_ignore_ascii_case("the") => (Some("the"), n),
            _ => (None, raw),
        };
        out.push((written.to_lowercase(), art, written.to_string()));
        rest = &rest[open + close + 2..];
    }
    out
}

/// Relations the conversational engine phrases.
pub const PHRASED: [&str; 13] = [
    "IsA", "HasProperty", "UsedFor", "CapableOf", "PartOf", "AtLocation", "Synonym", "RelatedTo", "Causes",
    "HasPrerequisite", "Antonym", "DistinctFrom", "MotivatedByGoal",
];

/// Reads the dump (gunzipped, one assertion per line) once.
pub fn read(input: impl BufRead) -> io::Result<(Articles, Cased, Vec<SurfacePair>)> {
    let mut articles: Articles = HashMap::new();
    let mut forms: HashMap<String, HashMap<String, u32>> = HashMap::new();
    let mut pairs = Vec::new();
    for line in input.lines() {
        let line = line?;
        let cols: Vec<&str> = line.splitn(5, '\t').collect();
        if cols.len() < 5 || !cols[4].contains("surfaceText") {
            continue;
        }
        let (Some(start), Some(end)) = (concept(cols[2]), concept(cols[3])) else { continue };
        let Ok(meta) = serde_json::from_str::<Value>(cols[4]) else { continue };
        let Some(text) = meta["surfaceText"].as_str() else { continue };
        let got = spans(text);
        let counts = ARTICLE_RELATIONS.contains(&cols[1].trim_start_matches("/r/"));
        for (name, art, written) in got.iter().filter(|_| counts) {
            let c = articles.entry(name.clone()).or_default();
            if written.chars().any(char::is_uppercase) {
                c.caps += 1;
                *forms.entry(name.clone()).or_default().entry(written.clone()).or_default() += 1;
            } else {
                c.lower += 1;
            }
            match art {
                Some("a") => c.a += 1,
                Some("an") => c.an += 1,
                Some(_) => {}
                None => c.bare += 1,
            }
        }
        let relation = cols[1].trim_start_matches("/r/");
        let weight = meta["weight"].as_f64().unwrap_or(0.0);
        let exact = got.len() == 2 && got[0].0 == start && got[1].0 == end;
        if weight >= 1.0 && exact && PHRASED.contains(&relation) {
            let sentence = tidy(&text.replace("[[", "").replace("]]", ""));
            if let Some(sentence) = sentence {
                pairs.push(SurfacePair {
                    start,
                    relation: relation.to_string(),
                    end,
                    sentence,
                    dataset: meta["dataset"].as_str().unwrap_or("").to_string(),
                    license: meta["license"].as_str().unwrap_or("").to_string(),
                });
            }
        }
    }
    let cased = forms
        .into_iter()
        .filter(|(n, _)| articles.get(n).is_some_and(|c| c.caps > c.lower && c.caps >= 3))
        .filter_map(|(n, f)| Some((n, f.into_iter().max_by(|a, b| a.1.cmp(&b.1).then(b.0.cmp(&a.0)))?.0)))
        .collect();
    Ok((articles, cased, pairs))
}

/// Capitalised, one space between words, ending with a full stop; `None` for text with
/// markup, digits-only or under 3 words.
pub fn tidy(s: &str) -> Option<String> {
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if s.split(' ').count() < 3 || s.contains(['*', '<', '>', '{', '}', '|']) {
        return None;
    }
    let mut c = s.chars();
    let first = c.next()?;
    let mut out: String = first.to_uppercase().chain(c).collect();
    if !out.ends_with(['.', '!', '?']) {
        out.push('.');
    }
    Some(out)
}

/// Articles as TSV (name, a, an, bare, caps, lower, cased form), sorted, for caching.
pub fn articles_tsv(a: &Articles, cased: &Cased) -> String {
    let mut rows: Vec<(&String, &ArticleCounts)> = a.iter().collect();
    rows.sort_by(|a, b| a.0.cmp(b.0));
    rows.iter().map(|(n, c)| format!("{n}\t{}\t{}\t{}\t{}\t{}\t{}\n", c.a, c.an, c.bare, c.caps, c.lower, cased.get(*n).map_or("", String::as_str))).collect()
}

pub fn parse_articles(text: &str) -> (Articles, Cased) {
    let (mut a, mut cased) = (Articles::new(), Cased::new());
    for l in text.lines() {
        let f: Vec<&str> = l.split('\t').collect();
        let n = |i: usize| f.get(i).and_then(|x| x.parse().ok());
        let (Some(name), Some(ca), Some(can), Some(bare)) = (f.first(), n(1), n(2), n(3)) else { continue };
        a.insert(name.to_string(), ArticleCounts { a: ca, an: can, bare, caps: n(4).unwrap_or(0), lower: n(5).unwrap_or(0) });
        if let Some(form) = f.get(6).filter(|x| !x.is_empty()) {
            cased.insert(name.to_string(), form.to_string());
        }
    }
    (a, cased)
}

fn question_for(relation: &str) -> Question {
    match relation {
        "UsedFor" | "CapableOf" => Question::UsedFor,
        "AtLocation" => Question::Where,
        "Causes" => Question::Effects,
        "Antonym" | "DistinctFrom" => Question::Opposite,
        _ => Question::WhatIs,
    }
}

/// The sentence with its two concepts (and any article before them) replaced by X and Y,
/// lower case, without the final full stop; `None` when either concept is missing or the
/// concepts come in the reverse order.
pub fn pattern(p: &SurfacePair) -> Option<String> {
    let low = p.sentence.to_lowercase();
    let low = low.trim_end_matches('.');
    let words: Vec<&str> = low.split(' ').collect();
    let find = |name: &str, from: usize| -> Option<(usize, usize)> {
        let n: Vec<&str> = name.split(' ').collect();
        (from..=words.len().checked_sub(n.len())?).find(|&i| words[i..i + n.len()] == n[..]).map(|i| (i, i + n.len()))
    };
    let (s0, s1) = find(&p.start, 0)?;
    let (e0, e1) = find(&p.end, s1)?;
    let art = |i: usize| i > 0 && matches!(words[i - 1], "a" | "an" | "the");
    let (s0, e0) = (if art(s0) { s0 - 1 } else { s0 }, if art(e0) && e0 > s1 { e0 - 1 } else { e0 });
    let mut out: Vec<&str> = words[..s0].to_vec();
    out.push("x");
    out.extend(&words[s1..e0]);
    out.push("y");
    out.extend(&words[e1..]);
    Some(out.join(" "))
}

/// Formula lines from `data/converse/formulas.txt`, lower case, X and Y as `x` and `y`.
pub fn parse_formulas(text: &str) -> Vec<String> {
    text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')).map(|l| l.to_lowercase()).collect()
}

/// Why a surface pair is left out, if it is: a formula (its text), the same concept twice, or
/// concepts not found in order.
pub fn rejected(p: &SurfacePair, formulas: &[String]) -> Option<String> {
    if p.start == p.end {
        return Some("same concept twice".into());
    }
    let Some(pat) = pattern(p) else { return Some("concepts reversed or not found".into()) };
    formulas.iter().find(|f| **f == pat).cloned()
}

/// Most surface pairs kept per subject, so a few well-described concepts don't dominate.
const SURFACE_PER_SUBJECT: u32 = 4;

/// Surface pairs as training pairs: a one-fact frame and the crowd's sentence.
pub fn to_pairs(pairs: &[SurfacePair], licence: &str) -> Vec<Pair> {
    let mut per: HashMap<&str, u32> = HashMap::new();
    pairs
        .iter()
        .filter(|s| {
            let n = per.entry(s.start.as_str()).or_default();
            *n += 1;
            *n <= SURFACE_PER_SUBJECT
        })
        .map(|s| {
            let mut f = Frame::social(ReplyType::Answer);
            f.question = question_for(&s.relation);
            f.subject = Some(Entity { name: s.start.clone(), sense: None });
            f.relation = Some(s.relation.clone());
            f.objects = vec![Object { name: s.end.clone(), relation: None, via: None, via_relation: None, label: None }];
            f.credit = vec![format!("ConceptNet 5.7 ({}; {})", s.dataset, s.license)];
            // A property the writer hedged ("Peppers can be red.") is a "can be" frame.
            f.maybe = s.relation == "HasProperty" && crate::split::words(&s.sentence).iter().any(|w| w == "can");
            Pair { source: "surface".into(), licence: licence.into(), attribution: Some("ConceptNet 5.7 surface text".into()), frame: f, text: s.sentence.clone(), template: None }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_articles_and_exact_pairs() {
        let dump = concat!(
            "/a/x\t/r/UsedFor\t/c/en/microwave\t/c/en/heat_food\t{\"dataset\": \"/d/conceptnet/4/en\", \"license\": \"cc:by-sa/4.0\", \"surfaceText\": \"[[a microwave]] is used for [[heat food]]\", \"weight\": 1.0}\n",
            "/a/y\t/r/IsA\t/c/en/water\t/c/en/liquid\t{\"surfaceText\": \"[[water]] is [[a liquid]]\", \"weight\": 0.5}\n",
            "/a/z\t/r/IsA\t/c/en/dog\t/c/en/pet\t{\"surfaceText\": \"[[dogs]] are [[pets]]\", \"weight\": 2.0}\n",
        );
        let (a, c, p) = read(dump.as_bytes()).unwrap();
        assert_eq!(article(&a, "microwave"), Some("a"));
        assert_eq!(article(&a, "water"), None, "one bare sentence is too little to tell");
        assert_eq!(article(&a, "unicorn"), None);
        assert_eq!(p.len(), 1);
        assert_eq!(p[0].sentence, "A microwave is used for heat food.");
        assert_eq!(parse_articles(&articles_tsv(&a, &c)), (a, c));
    }
}
