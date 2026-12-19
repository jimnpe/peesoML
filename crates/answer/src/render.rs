//! Turning the selected facts into a reply with the `.lang` templates: one sentence per
//! relation (in ranked order), seed-pack facts as their own explanation, and a hedge in front
//! when the facts are only middling.

use storage_mmap::Relation;

use crate::fact::Fact;
use crate::intent::Intent;
use crate::templates::Templates;

fn template_name(f: &Fact) -> String {
    match (f.relation, f.incoming) {
        (Relation::Causes, true) => "CausedBy".to_string(),
        (r, _) => format!("{r:?}"),
    }
}

fn lower_first(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_lowercase().chain(c).collect(),
        None => String::new(),
    }
}

pub fn reply(t: &Templates, intent: &Intent, facts: &[Fact], hedged: bool) -> String {
    if let Intent::IsProperty(x, y) = intent {
        let yes = facts.iter().any(|f| f.relation != Relation::Antonym);
        return match (hedged, yes) {
            (false, _) => t.yes_no(yes, x, y, &[]),
            (true, true) => t.facts("YesHedged", x, &[]).replace("{y}", y),
            (true, false) => t.facts("NoHedged", x, &[]).replace("{y}", y),
        };
    }
    let subject = match intent {
        Intent::WhatIs(x) | Intent::UsedFor(x) | Intent::Where(x) | Intent::Effects(x) | Intent::CausesOf(x) | Intent::Why(x) | Intent::Opposite(x) => x.as_str(),
        _ => "",
    };
    let mut sentences: Vec<String> = Vec::new();
    let mut groups: Vec<(String, Vec<String>)> = Vec::new();
    for f in facts {
        if let Some(text) = &f.text {
            sentences.push(text.clone());
            continue;
        }
        let name = template_name(f);
        match groups.iter_mut().find(|g| g.0 == name) {
            Some(g) => g.1.push(f.answer().to_string()),
            None => groups.push((name, vec![f.answer().to_string()])),
        }
    }
    let mut parts: Vec<String> = groups.iter().map(|(name, list)| t.facts(name, subject, list)).collect();
    parts.extend(sentences);
    let text = parts.join(" ");
    if hedged { t.say("hedged", &[("text", &lower_first(&text))]) } else { text }
}
