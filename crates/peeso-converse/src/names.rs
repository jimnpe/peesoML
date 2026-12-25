//! How names are written and what kind they are, the same at data time and at run time.
//!
//! `converse-data` builds the table from its grammar (WordNet's capitalised lemmas, the
//! capitals ConceptNet's writers used, mass nouns from Simple English Wikipedia usage) and
//! writes it as `names.tsv`; the model directory keeps a copy. The table gives:
//! - the written form of a name ("kent" → "Kent", "silent night" → "Silent Night"), else
//!   each word's own capital ("czech ice hockey forward" → "Czech ice hockey forward");
//! - its kind: `proper` (a name: no article) or `mass` (its head word takes no article),
//!   which the frame carries to the network as a tag after the name.

use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::Path;

use crate::Frame;

/// Whether the last word of a written name starts with a capital ("God", "English
/// Channel"; not "Jerusalem cherry"): such a name takes no "a"/"an".
pub fn capital_head(shown: &str) -> bool {
    shown.rsplit(' ').next().and_then(|w| w.chars().next()).is_some_and(char::is_uppercase)
}

#[derive(Clone, Debug, Default)]
pub struct NameTable {
    shown: HashMap<String, String>,
    kind: HashMap<String, &'static str>,
    /// The dictionary's uncounted words (`countability.tsv` beside the table): mass,
    /// plural-only, adjective and verb, for names the table has never seen.
    pub dict: crate::countability::Dictionary,
}

pub const PROPER: &str = "proper";
pub const MASS: &str = "mass";

impl NameTable {
    pub fn insert_shown(&mut self, low: &str, shown: &str) {
        self.shown.insert(low.to_string(), shown.to_string());
    }

    pub fn insert_kind(&mut self, low: &str, kind: &'static str) {
        self.kind.insert(low.to_string(), kind);
    }

    pub fn parse(text: &str) -> Self {
        let mut t = Self::default();
        for l in text.lines() {
            let f: Vec<&str> = l.split('\t').collect();
            let Some(low) = f.first().filter(|x| !x.is_empty()) else { continue };
            if let Some(s) = f.get(1).filter(|s| !s.is_empty()) {
                t.insert_shown(low, s);
            }
            match f.get(2) {
                Some(&"proper") => t.insert_kind(low, PROPER),
                Some(&"mass") => t.insert_kind(low, MASS),
                _ => {}
            }
        }
        t
    }

    pub fn load(path: &Path) -> io::Result<Self> {
        let mut t = Self::parse(&fs::read_to_string(path)?);
        t.dict = crate::countability::load(&path.with_file_name("countability.tsv")).unwrap_or_default();
        Ok(t)
    }

    pub fn to_tsv(&self) -> String {
        let mut keys: Vec<&String> = self.shown.keys().chain(self.kind.keys()).collect();
        keys.sort();
        keys.dedup();
        keys.iter().map(|k| format!("{k}\t{}\t{}\n", self.shown.get(*k).map_or("", String::as_str), self.kind.get(*k).copied().unwrap_or(""))).collect()
    }

    /// The name as written: its own entry, else each word's capital where the word has one.
    pub fn shown(&self, name: &str) -> String {
        if let Some(s) = self.shown.get(name) {
            return s.clone();
        }
        if !name.contains(' ') {
            return name.to_string();
        }
        name.split(' ').map(|w| self.shown.get(w).filter(|s| s.contains(char::is_uppercase)).cloned().unwrap_or_else(|| w.to_string())).collect::<Vec<_>>().join(" ")
    }

    /// `proper` for a name, `mass` when its head word takes no article.
    pub fn kind(&self, name: &str) -> Option<&'static str> {
        if self.kind.get(name) == Some(&PROPER) || capital_head(&self.shown(name)) {
            return Some(PROPER);
        }
        if crate::countability::bare(&self.dict, name) == Some(true) {
            return Some(MASS);
        }
        let head = name.rsplit(' ').next().unwrap_or(name);
        self.kind.get(name).or_else(|| self.kind.get(head)).copied().filter(|k| *k == MASS)
    }

    /// Puts each concept's kind on the frame (concepts said in the user's own word get none).
    pub fn annotate(&self, f: &mut Frame) {
        let mut kinds: Vec<(String, String)> = f.concepts().into_iter().filter(|c| f.say(c) == *c).filter_map(|c| Some((c.to_string(), self.kind(c)?.to_string()))).collect();
        // What something is a kind of is counted ("a language"), as `phrasing::fill` writes it.
        if f.relation.as_deref() == Some("IsA") {
            let objects: Vec<&str> = f.objects.iter().map(|o| o.name.as_str()).collect();
            kinds.retain(|(c, k)| !(k == MASS && objects.contains(&c.as_str()) && crate::countability::both(&self.dict, c)));
        }
        f.kinds = kinds.into_iter().collect();
    }

    /// Says actions as actions (`countability::verbal`) where the relation names them as
    /// things; generated frames get this before they are written, chat's before it speaks.
    pub fn verbal(&self, f: &mut Frame) {
        verbal(&self.dict, f);
    }
}

pub fn verbal(dict: &crate::countability::Dictionary, f: &mut Frame) {
    // the repo admin (2026-12-22): after "used for", "can cause", "needs" and the like an action is said
    // as one ("meeting new people", not "meet new people").
    let things = matches!(f.relation.as_deref(), Some("UsedFor" | "Causes" | "HasPrerequisite" | "CausesDesire" | "HasSubevent" | "HasFirstSubevent" | "HasLastSubevent"));
    if !things && f.question != crate::frame::Question::WhatIf {
        return;
    }
    // The parent stays a thing: "as a drink, it can cause ...".
    let names: Vec<String> = f.concepts().into_iter().filter(|c| f.say(c) == *c && f.parent.as_deref() != Some(*c)).map(str::to_string).collect();
    for c in names {
        if let Some(said) = crate::countability::verbal(dict, &c) {
            f.kinds.remove(&c);
            f.slang.push(crate::frame::Slang { said, means: c });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shown_and_kinds() {
        let t = NameTable::parse("kent\tKent\tproper\nczech\tCzech\t\nwater\t\tmass\nsilent night\tSilent Night\tproper\n");
        assert_eq!(t.shown("kent"), "Kent");
        assert_eq!(t.shown("czech ice hockey forward"), "Czech ice hockey forward");
        assert_eq!(t.shown("dog"), "dog");
        assert_eq!(t.kind("silent night"), Some(PROPER));
        assert_eq!(t.kind("salt water"), Some(MASS));
        assert_eq!(t.kind("dog"), None);
        assert_eq!(t.kind("czech"), Some(PROPER), "written with a capital");
        assert_eq!(NameTable::parse(&t.to_tsv()).to_tsv(), t.to_tsv());
    }
}
