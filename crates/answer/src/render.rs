//! Turning the selected facts into a reply with the `.lang` templates: one sentence per
//! relation (in ranked order) and seed-pack facts as their own explanation.

use storage_mmap::Relation;

use crate::fact::Fact;
use crate::intent::Intent;
use crate::templates::Templates;

fn template_name(f: &Fact, common: bool) -> String {
    match (f.relation, f.incoming) {
        (r, _) if common => format!("Common{r:?}"),
        (Relation::Causes, true) => "CausedBy".to_string(),
        (r, _) => format!("{r:?}"),
    }
}

/// The concept a single-subject question asks about ("" for others).
pub fn subject(intent: &Intent) -> &str {
    match intent {
        Intent::WhatIs(x) | Intent::UsedFor(x) | Intent::Where(x) | Intent::Effects(x) | Intent::CausesOf(x) | Intent::Why(x) | Intent::Opposite(x) => x.as_str(),
        _ => "",
    }
}

pub fn reply(t: &Templates, intent: &Intent, facts: &[Fact]) -> String {
    if let Intent::IsProperty(x, y) = intent {
        let yes = facts.iter().any(|f| f.relation != Relation::Antonym);
        return t.yes_no(yes, x, y, &[]);
    }
    let pair;
    let subject = match intent {
        Intent::CommonGround(x, y) => {
            pair = format!("{x} and {y}");
            pair.as_str()
        }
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
        let name = template_name(f, matches!(intent, Intent::CommonGround(..)));
        match groups.iter_mut().find(|g| g.0 == name) {
            Some(g) => g.1.push(f.answer().to_string()),
            None => groups.push((name, vec![f.answer().to_string()])),
        }
    }
    let mut parts: Vec<String> = groups.iter().map(|(name, list)| t.facts(name, subject, list)).collect();
    parts.extend(sentences);
    parts.join(" ")
}
