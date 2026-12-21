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
    if q == Question::Why && f.objects.len() > 1 {
        f.confidence = Confidence::Unsure;
    }
    Some(f)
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
