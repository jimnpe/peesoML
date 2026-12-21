//! The allowed phrasing list: words a conversational-engine sentence may use beyond the frame's own names and
//! function words. Per kind of frame, so a wrong relation wording is caught ("a kind of" is
//! for IsA, not HasProperty): the words of `data/converse/phrasing.lang`'s variants for that
//! relation or question type, plus the reviewed extras in `data/converse/allowed.txt`.

use std::collections::{HashMap, HashSet};

use crate::Frame;
use crate::frame::Question;
use crate::nn::vocab::tokens;
use crate::phrasing::Variants;

#[derive(Clone, Debug, Default)]
pub struct Allowed {
    by_family: HashMap<String, HashSet<String>>,
}

/// A variant key's family: the key without its confidence tier (`UsedFor@probably` →
/// `UsedFor`; `why@unsure` → `why`).
fn family(key: &str) -> String {
    key.split('@').next().unwrap_or(key).to_string()
}

/// The words of a variant body: literal words, and both forms of `{key:a|b}`.
fn body_words(body: &str) -> Vec<String> {
    let mut text = String::new();
    let mut rest = body;
    while let Some(open) = rest.find('{') {
        let Some(close) = rest[open..].find('}') else { break };
        text.push_str(&rest[..open]);
        if let Some((_, forms)) = rest[open + 1..open + close].split_once(':') {
            text.push(' ');
            text.push_str(&forms.replace('|', " "));
        }
        text.push(' ');
        rest = &rest[open + close + 1..];
    }
    text.push_str(rest);
    tokens(&text).into_iter().filter(|w| w.chars().any(char::is_alphabetic)).collect()
}

impl Allowed {
    /// From the variants and the extras file (`<family> => word word …`; family `any` for
    /// every frame).
    pub fn build(v: &Variants, extras: &str) -> Result<Self, String> {
        let mut a = Self::default();
        for (key, body) in v.all() {
            a.by_family.entry(family(key)).or_default().extend(body_words(body));
        }
        for (n, line) in extras.lines().enumerate() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let (fam, words) = line.split_once("=>").ok_or_else(|| format!("allowed.txt line {}: expected `<family> => words`", n + 1))?;
            a.by_family.entry(fam.trim().to_string()).or_default().extend(tokens(words));
        }
        Ok(a)
    }

    /// The families whose words a sentence for `f` may use.
    pub fn families(f: &Frame) -> Vec<String> {
        let rel = format!("{}{}", f.relation.as_deref().unwrap_or("-"), if f.incoming { "^-1" } else { "" });
        let mut out = vec!["any".to_string(), rel.clone()];
        let mut add = |xs: &[&str]| out.extend(xs.iter().map(|x| x.to_string()));
        match f.question {
            Question::IsProperty => add(&["is_property.yes", "is_property.no", "is_property.none_known"]),
            Question::WhatIf => add(&["what_if.direct", "what_if.indirect", "what_if.both"]),
            Question::Why => add(&["why", "why.step", "why.needs", "why.then", "why.then_needs"]),
            Question::Common => out.push(format!("common.{rel}")),
            _ => {}
        }
        out
    }

    pub fn for_frame(&self, f: &Frame) -> HashSet<&str> {
        Self::families(f).iter().filter_map(|k| self.by_family.get(k)).flat_map(|s| s.iter().map(String::as_str)).collect()
    }
}
