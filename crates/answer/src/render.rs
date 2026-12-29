//! Turning the selected facts into a reply with the `.lang` templates: one sentence per
//! relation (in ranked order) and seed-pack facts as their own explanation.

use storage_mmap::Relation;

use crate::fact::Fact;
use crate::intent::Intent;
use crate::templates::Templates;
use crate::{ONLINE_CREDIT, reason};

/// Every credit of the facts, once, in order.
pub fn credits(facts: &[Fact]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for c in facts.iter().flat_map(|f| &f.credits) {
        if !out.contains(c) {
            out.push(c.clone());
        }
    }
    out
}

/// A fact read online is never used without saying where it was read, in short; "where did you
/// learn that?" has the details.
pub fn with_online_credit(text: String, facts: &[Fact]) -> String {
    let mut online: Vec<String> = Vec::new();
    for c in facts.iter().flat_map(|f| &f.credits).filter(|c| c.starts_with(ONLINE_CREDIT)) {
        let c = crate::short(c, false);
        if !online.contains(&c) {
            online.push(c);
        }
    }
    if online.is_empty() { text } else { format!("{text} ({})", online.join("; ")) }
}

/// The whole reply for the chosen facts, whatever the question type.
pub fn compose(t: &Templates, intent: &Intent, facts: &[Fact], hedged: bool) -> String {
    let text = match intent {
        Intent::WhatIf(x) => reason::what_if_reply(t, x, facts),
        Intent::Why(_) => reason::why_reply(t, facts),
        _ => reply(t, intent, facts, hedged),
    };
    with_online_credit(text, facts)
}

fn template_name(f: &Fact, common: bool, hedged: bool) -> String {
    match (f.relation, f.incoming) {
        (Relation::HasProperty, false) if hedged => if common { "CommonHasPropertyMaybe" } else { "HasPropertyMaybe" }.to_string(),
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

/// Words for stuff, not things: no "a" before them ("Linux is software").
const STUFF: [&str; 40] = [
    "software", "hardware", "malware", "information", "music", "food", "water", "art", "data", "equipment", "furniture", "money", "research", "advice", "knowledge", "energy", "matter", "material", "stuff", "clothing",
    "weather", "traffic", "news", "evidence", "metal", "plastic", "science", "mathematics", "physics", "chemistry", "biology", "history", "philosophy", "medicine", "technology", "entertainment", "education", "literature", "poetry", "grammar",
];

/// What a thing is, said with "a" or "an" when it is one of a kind: "social networking platform"
/// → "a social networking platform"; "software", "the capital", "cats", "Linux", "in italy" and
/// "very old" stay as they are.
fn kind_of(template: &str, x: &str) -> String {
    let words: Vec<&str> = x.split(' ').collect();
    let (first, last) = (words[0].to_lowercase(), words[words.len() - 1].to_lowercase());
    let counted = ["a", "an", "the", "one", "some", "any", "every", "each", "this", "that", "my", "your", "its", "their", "his", "her", "our", "no"];
    let plural = last.ends_with('s') && !["ss", "us", "is", "ys"].iter().any(|e| last.ends_with(e)) && last.len() > 3;
    // "In italy", "thousands of years old", "made of steel": no kind of thing, so no "a".
    let ties = ["in", "on", "at", "from", "near", "of", "part", "made", "found", "used", "thousands", "hundreds", "millions", "many", "very", "more", "most", "less", "too", "so", "not", "about", "like"];
    let quality = ["old", "new", "big", "small", "large", "young", "long", "tall", "high", "low", "short", "wide", "deep", "famous", "popular", "important", "good", "bad", "great", "beautiful", "dangerous", "useful", "ancient", "modern"];
    let bare = ties.contains(&first.as_str()) || quality.contains(&last.as_str()) || counted.contains(&first.as_str()) || first.chars().next().is_some_and(|c| c.is_uppercase() || c.is_ascii_digit()) || plural || STUFF.contains(&last.as_str()) || last.ends_with("ness") || last.ends_with("ism");
    if template != "IsA" || bare || x.is_empty() { x.to_string() } else { format!("{} {x}", crate::inherit::article(x)) }
}

/// `hedged`: a HasProperty fact is not strong, so that relation says "can be".
pub fn reply(t: &Templates, intent: &Intent, facts: &[Fact], hedged: bool) -> String {
    if let Intent::IsProperty(x, y) = intent {
        let yes = facts.iter().any(|f| f.relation != Relation::Antonym);
        // A yes from properties only, none of them strong, says "can be"; IsA stays plain.
        let maybe = yes && hedged && facts.iter().all(|f| f.relation != Relation::IsA);
        return t.yes_no(yes, maybe, x, y, &[]);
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
        let name = template_name(f, matches!(intent, Intent::CommonGround(..)), hedged);
        match groups.iter_mut().find(|g| g.0 == name) {
            Some(g) => g.1.push(kind_of(&name, f.answer())),
            None => groups.push((name.clone(), vec![kind_of(&name, f.answer())])),
        }
    }
    let mut parts: Vec<String> = groups.iter().map(|(name, list)| t.facts(name, subject, list)).collect();
    parts.extend(sentences);
    parts.join(" ")
}
