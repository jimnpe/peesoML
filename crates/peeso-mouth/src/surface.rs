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
}

pub type Articles = HashMap<String, ArticleCounts>;

/// The article to put before `name`: `Some("a")`/`Some("an")` when at least a quarter of the
/// writers used one (many surface templates write every concept bare, "[[x]] is related to
/// [[y]]", so a bare majority says little), `Some("")` otherwise, `None` when nobody wrote it.
pub fn article(articles: &Articles, name: &str) -> Option<&'static str> {
    let c = articles.get(name)?;
    let with = c.a + c.an;
    if with == 0 && c.bare == 0 {
        return None;
    }
    Some(if with > 0 && with * 3 >= c.bare { if c.an > c.a { "an" } else { "a" } } else { "" })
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

/// The text inside the first two `[[...]]` spans, with any leading article split off.
fn spans(text: &str) -> Vec<(String, Option<&'static str>)> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(open) = rest.find("[[") {
        let Some(close) = rest[open..].find("]]") else { break };
        let inner = rest[open + 2..open + close].trim().to_lowercase();
        let (art, name) = match inner.split_once(' ') {
            Some(("a", n)) => (Some("a"), n.to_string()),
            Some(("an", n)) => (Some("an"), n.to_string()),
            Some(("the", n)) => (Some("the"), n.to_string()),
            _ => (None, inner.clone()),
        };
        out.push((name, art));
        rest = &rest[open + close + 2..];
    }
    out
}

/// Relations the mouth phrases.
pub const PHRASED: [&str; 13] = [
    "IsA", "HasProperty", "UsedFor", "CapableOf", "PartOf", "AtLocation", "Synonym", "RelatedTo", "Causes",
    "HasPrerequisite", "Antonym", "DistinctFrom", "MotivatedByGoal",
];

/// Reads the dump (gunzipped, one assertion per line) once.
pub fn read(input: impl BufRead) -> io::Result<(Articles, Vec<SurfacePair>)> {
    let mut articles: Articles = HashMap::new();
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
        for (name, art) in &got {
            let c = articles.entry(name.clone()).or_default();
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
    Ok((articles, pairs))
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

/// Articles as TSV (name, a, an, bare), sorted, for caching between runs.
pub fn articles_tsv(a: &Articles) -> String {
    let mut rows: Vec<(&String, &ArticleCounts)> = a.iter().collect();
    rows.sort_by(|a, b| a.0.cmp(b.0));
    rows.iter().map(|(n, c)| format!("{n}\t{}\t{}\t{}\n", c.a, c.an, c.bare)).collect()
}

pub fn parse_articles(text: &str) -> Articles {
    text.lines()
        .filter_map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            let n = |i: usize| f.get(i)?.parse().ok();
            Some((f.first()?.to_string(), ArticleCounts { a: n(1)?, an: n(2)?, bare: n(3)? }))
        })
        .collect()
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
        let (a, p) = read(dump.as_bytes()).unwrap();
        assert_eq!(article(&a, "microwave"), Some("a"));
        assert_eq!(article(&a, "water"), Some(""));
        assert_eq!(article(&a, "unicorn"), None);
        assert_eq!(p.len(), 1);
        assert_eq!(p[0].sentence, "A microwave is used for heat food.");
        assert_eq!(parse_articles(&articles_tsv(&a)), a);
    }
}
