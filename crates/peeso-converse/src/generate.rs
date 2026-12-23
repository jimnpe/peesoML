//! Frames from the base graph, made the way chat makes replies: for each sampled concept the
//! answering crate is asked fixed questions ("what is X?", "what is X used for?", …) and each
//! reply that states facts becomes a frame. So training frames carry exactly what the memory
//! would decide (ranking, cut-offs, senses), never a fact chat would not show.

use answer::{Answerer, Intent, Reply, Tier};

use crate::frame::{Confidence, Entity, Frame, Object, Question, ReplyType};

/// The credit label at the end of a chain sentence ("… [read: ConceptNet 5.7, …]").
fn split_label(text: &str) -> (&str, Option<&str>) {
    match text.rfind(" [") {
        Some(i) if text.ends_with(']') => (text[..i].trim_end_matches('.'), Some(&text[i + 1..])),
        _ => (text.trim_end_matches('.'), None),
    }
}

fn question(intent: &Intent) -> Option<(Question, Option<&str>, Option<&str>)> {
    Some(match intent {
        Intent::WhatIs(x) => (Question::WhatIs, Some(x.as_str()), None),
        Intent::UsedFor(x) => (Question::UsedFor, Some(x), None),
        Intent::Where(x) => (Question::Where, Some(x), None),
        Intent::Effects(x) => (Question::Effects, Some(x), None),
        Intent::CausesOf(x) => (Question::CausesOf, Some(x), None),
        Intent::Why(x) => (Question::Why, Some(x), None),
        Intent::Opposite(x) => (Question::Opposite, Some(x), None),
        Intent::CommonGround(x, y) => (Question::Common, Some(x), Some(y)),
        Intent::WhatIf(x) => (Question::WhatIf, Some(x), None),
        Intent::IsProperty(x, y) => (Question::IsProperty, Some(x), Some(y)),
        _ => return None,
    })
}

/// The frame for a reply that states facts; `None` for "I don't know", hand-written lines and
/// replies built from seed-pack explanations (those are already hand-written sentences).
pub fn frame(a: &Answerer, reply: &Reply) -> Option<Frame> {
    if let (Tier::DontKnow, Intent::IsProperty(x, y)) = (reply.tier, &reply.intent) {
        return Some(none_known(x, y));
    }
    if reply.tier == Tier::DontKnow || reply.facts.is_empty() {
        return None;
    }
    if reply.facts.iter().any(|f| f.credits.iter().any(|c| c.contains("seed pack"))) {
        return None;
    }
    let (q, x, y) = question(&reply.intent)?;
    let mut f = Frame::social(ReplyType::Answer);
    f.question = q;
    let sense = reply.facts.iter().find(|f| f.sense != 0).and_then(|fact| {
        let names = a.knowledge.graphs.first()?.sense_names();
        names.get(fact.sense.trailing_zeros() as usize).cloned()
    });
    f.subject = x.map(|x| Entity { name: x.to_string(), sense });
    f.other = y.map(|y| Entity { name: y.to_string(), sense: None });
    let mut facts = reply.facts.as_slice();
    if reply.tier == Tier::Inherited {
        f.confidence = Confidence::Probably;
        f.parent = Some(facts[0].answer().to_string());
        facts = &facts[1..];
    }
    let main = facts.first()?;
    f.relation = Some(main.relation.name().to_string());
    f.incoming = main.incoming;
    for fact in facts {
        for c in &fact.credits {
            if !f.credit.contains(c) {
                f.credit.push(c.clone());
            }
        }
        let mut o = Object { name: fact.answer().to_string(), relation: None, via: None, via_relation: None, label: None };
        if let Some(text) = &fact.text {
            match q {
                Question::WhatIf => {
                    let (d, via) = text.strip_suffix(')')?.split_once(" (through ")?;
                    o.name = d.to_string();
                    o.via = Some(via.to_string());
                    o.via_relation = Some("depends".into());
                }
                Question::Why => {
                    let (sentence, label) = split_label(text);
                    if let Some(l) = label {
                        f.credit_labels.push(l.to_string());
                        o.label = Some(f.credit_labels.len() - 1);
                    }
                    o.name = fact.from.clone();
                    if fact.relation != main.relation {
                        o.relation = Some(fact.relation.name().to_string());
                    }
                    for (cue, rel) in [(", which can be caused by ", "Causes"), (", which needs ", "HasPrerequisite")] {
                        if let Some((_, z)) = sentence.split_once(cue) {
                            o.via = Some(z.to_string());
                            o.via_relation = Some(rel.to_string());
                        }
                    }
                }
                _ => return None,
            }
        }
        f.objects.push(o);
    }
    if q == Question::IsProperty {
        f.yes = Some(facts.iter().any(|x| x.relation != storage_mmap::Relation::Antonym));
    }
    // "can be" exactly when chat's own reply says it (`answer::hedged`).
    let hedged = answer::hedged(facts, &a.cfg);
    f.maybe = match q {
        Question::IsProperty => f.yes == Some(true) && hedged && facts.iter().all(|x| x.relation != storage_mmap::Relation::IsA),
        _ => hedged && main.relation == storage_mmap::Relation::HasProperty,
    };
    if q == Question::Why && f.objects.len() > 1 {
        f.confidence = Confidence::Unsure;
    }
    Some(f)
}

/// "is X Y?" when no fact links them: "not that I know of".
pub fn none_known(x: &str, y: &str) -> Frame {
    let mut f = Frame::social(ReplyType::Answer);
    f.question = Question::IsProperty;
    f.subject = Some(Entity { name: x.to_string(), sense: None });
    f.other = Some(Entity { name: y.to_string(), sense: None });
    f.yes = Some(false);
    f.confidence = Confidence::NoneKnown;
    f
}

fn ask(a: &mut Answerer, line: &str) -> Option<(Frame, String)> {
    let r = a.answer(line).ok()?;
    Some((frame(a, &r)?, r.text))
}

/// Every frame for the sampled concepts, with chat's own sentence: the fixed questions, then
/// "is X Y?" for each one-word IsA or HasProperty object shown (yes), the opposite of a
/// property (no), and a property of another concept (unrelated: "not that I know of"), then
/// common ground for concepts that share an IsA parent.
pub fn graph_frames(a: &mut Answerer, subjects: &[String]) -> Vec<(Frame, String)> {
    let mut frames: Vec<(Frame, String)> = Vec::new();
    let mut by_parent: std::collections::BTreeMap<String, Vec<String>> = Default::default();
    let mut properties: Vec<String> = Vec::new();
    for (i, x) in subjects.iter().enumerate() {
        let mut yes_no: Vec<String> = Vec::new();
        for q in questions(x) {
            let Some((f, t)) = ask(a, &q) else { continue };
            let rel = f.relation.clone().unwrap_or_default();
            if f.question == Question::WhatIs && rel == "IsA" {
                by_parent.entry(f.objects[0].name.clone()).or_default().push(x.clone());
            }
            if f.question == Question::WhatIs && (rel == "IsA" || rel == "HasProperty") {
                for o in f.objects.iter().filter(|o| !o.name.contains(' ')) {
                    yes_no.push(format!("is {x} {}?", o.name));
                    if rel == "HasProperty" {
                        properties.push(o.name.clone());
                        if let Some((opp, _)) = ask(a, &format!("what is the opposite of {}?", o.name)) {
                            yes_no.extend(opp.objects.iter().filter(|p| !p.name.contains(' ')).map(|p| format!("is {x} {}?", p.name)).take(1));
                        }
                    }
                }
            }
            frames.push((f, t));
        }
        // A property some other concept has, asked of this one.
        if let Some(p) = properties.get(i * 7919 % properties.len().max(1)) {
            yes_no.push(format!("is {x} {p}?"));
        }
        for q in yes_no {
            frames.extend(ask(a, &q).filter(|(f, _)| f.subject.as_ref().is_some_and(|s| s.name == *x)));
        }
    }
    for group in by_parent.values() {
        for w in group.chunks(2).filter(|w| w.len() == 2) {
            frames.extend(ask(a, &format!("what do {} and {} have in common?", w[0], w[1])));
        }
    }
    frames
}

/// The fixed questions asked about one concept (more come from the replies: is-property
/// questions about its properties).
pub fn questions(x: &str) -> Vec<String> {
    vec![
        format!("what is {x}?"),
        format!("what is {x} used for?"),
        format!("where is {x}?"),
        format!("what does {x} cause?"),
        format!("what could cause {x}?"),
        format!("explain why {x}"),
        format!("what is the opposite of {x}?"),
        format!("what happens if {x} stops?"),
    ]
}

/// Names worth asking about: lower-case letters, digits, spaces and hyphens, 1–3 words.
pub fn askable(name: &str) -> bool {
    let words = name.split(' ').count();
    (1..=3).contains(&words) && name.len() >= 2 && name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == ' ' || c == '-') && name.chars().next().is_some_and(|c| c.is_ascii_lowercase())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_chain_labels() {
        assert_eq!(split_label("Fall can be caused by gravity. [read: ConceptNet 5.7]"), ("Fall can be caused by gravity", Some("[read: ConceptNet 5.7]")));
        assert_eq!(split_label("No label here."), ("No label here", None));
        assert!(askable("solid-state drive") && !askable("Cat") && !askable("a b c d") && !askable("x.y"));
    }
}
