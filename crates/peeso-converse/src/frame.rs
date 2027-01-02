//! The meaning frame: the conversational engine's only input. It holds what the HDC memory has already decided
//! (reply type, question type, subject and sense, relation, ranked objects, confidence tier,
//! credit, the user's own words to reuse), and nothing the conversational engine may change.
//!
//! Credit labels are never written by the conversational engine: a sentence marks where a label goes with
//! `{credit1}`, `{credit2}`, … and the system puts the frame's own label text there.

use serde::{Deserialize, Serialize};

/// What kind of reply this is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum ReplyType {
    Answer,
    /// Never phrased by the conversational engine (kept for completeness of the frame and for training data).
    DontKnow,
    /// A question back to the user, e.g. which sense they mean.
    Clarify,
    Greeting,
    Thanks,
    Farewell,
    /// A gentle line when the user is frustrated.
    Sympathy,
    /// A short start before the reply itself ("Sure.", "Got it.").
    Opener,
    /// Confirming something done ("OK, I'll remember that …"): never phrased by the conversational engine.
    Ack,
    /// "Where did you learn that?": the credit lines, never phrased by the conversational engine.
    Credit,
    /// Audit replies (`peeso audit`, what was read and when): never phrased by the conversational engine.
    Audit,
    /// Memory commands (remember, forget, list what you know about me): never phrased.
    Memory,
}

/// What the user asked (the answering crate's intents).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum Question {
    WhatIs,
    UsedFor,
    Where,
    Effects,
    CausesOf,
    Why,
    Opposite,
    Common,
    WhatIf,
    IsProperty,
    /// Not a question (greetings, thanks, …).
    None,
}

/// How sure the reply is; each tier has its own hedge that the conversational engine must keep.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum Confidence {
    /// Stated plainly.
    Plain,
    /// Inherited from a parent ("As a Y, X is probably …"): needs "probably" or "likely".
    Probably,
    /// Several candidates and no way to tell which applies ("I can't be sure which one applies").
    Unsure,
    /// "is X Y?" and no fact links them either way: needs "not that I know of".
    NoneKnown,
}

/// A concept as the memory chose it: its name and the word sense picked for it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entity {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sense: Option<String>,
}

/// One ranked object of the reply.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Object {
    pub name: String,
    /// This object's own relation when it differs from the frame's (why chains mix Causes and
    /// HasPrerequisite).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub relation: Option<String>,
    /// The concept in between, for two-step facts: "d (through a)" in what-if replies, the
    /// second cause in a why chain.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub via: Option<String>,
    /// How `via` is linked: "Causes" or "HasPrerequisite" (why chains), "depends" (what-if).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub via_relation: Option<String>,
    /// Index into `Frame::credit_labels` of the label shown right after this object, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<usize>,
}

/// A word the user used for a concept, to be said back instead of the concept's name.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Slang {
    pub said: String,
    pub means: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Frame {
    pub reply: ReplyType,
    pub question: Question,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subject: Option<Entity>,
    /// The second concept: Y in "do X and Y have in common", the property in "is X Y?".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub other: Option<Entity>,
    /// Relation name (storage-mmap's `Relation::name`), e.g. "UsedFor".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub relation: Option<String>,
    /// The relation was followed backwards (objects are causes, not effects).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub incoming: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub objects: Vec<Object>,
    /// "is X Y?": the answer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub yes: Option<bool>,
    pub confidence: Confidence,
    /// The IsA parent an inherited answer comes through ("As a Y, …").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
    /// Where the facts came from (dataset credits), for "where did you learn that?" and the
    /// faithfulness check. The conversational engine never writes them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub credit: Vec<String>,
    /// Labels that must appear in the reply, exactly, at `{credit<n>}` (1-based) markers.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub credit_labels: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub slang: Vec<Slang>,
    /// Clarify: the senses to choose between.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<String>,
    /// Chat marked the reply as a careful one on a sensitive topic: never phrased by the conversational engine.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub sensitive: bool,
    /// A HasProperty answer with a fact that is not strong: it says "can be" (repo admin, 2026-12-21).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub maybe: bool,
    /// Concept name → `proper` or `mass` (`names::NameTable::annotate`), for the articles.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub kinds: std::collections::BTreeMap<String, String>,
}

impl Frame {
    pub fn social(reply: ReplyType) -> Self {
        Self {
            reply,
            question: Question::None,
            subject: None,
            other: None,
            relation: None,
            incoming: false,
            objects: Vec::new(),
            yes: None,
            confidence: Confidence::Plain,
            parent: None,
            credit: Vec::new(),
            credit_labels: Vec::new(),
            slang: Vec::new(),
            options: Vec::new(),
            sensitive: false,
            maybe: false,
            kinds: Default::default(),
        }
    }

    /// The name to say for a concept: the user's own word for it when they used one.
    pub fn say<'a>(&'a self, name: &'a str) -> &'a str {
        self.slang.iter().find(|s| s.means == name).map_or(name, |s| s.said.as_str())
    }

    /// Every concept name the frame carries (subject, other, parent, objects and their vias).
    pub fn concepts(&self) -> Vec<&str> {
        let mut v: Vec<&str> = Vec::new();
        v.extend(self.subject.iter().map(|e| e.name.as_str()));
        v.extend(self.other.iter().map(|e| e.name.as_str()));
        v.extend(self.parent.iter().map(String::as_str));
        for o in &self.objects {
            v.push(&o.name);
            v.extend(o.via.iter().map(String::as_str));
        }
        v.extend(self.options.iter().map(String::as_str));
        v
    }

    /// The frame as the network reads it: field markers and the words of each field, in a
    /// fixed order. Concept words are the user's own word where one is given, so the copy
    /// mechanism can copy them exactly.
    pub fn encode(&self) -> Vec<String> {
        let tag = |s: &str| format!("<{s}>");
        let words = |s: &str| s.split_whitespace().map(str::to_string).collect::<Vec<_>>();
        let enum_name = |v: &dyn erased::Name| v.name();
        let mut t = vec![tag(&format!("reply={}", enum_name(&self.reply))), tag(&format!("q={}", enum_name(&self.question)))];
        t.push(tag(&format!("conf={}", enum_name(&self.confidence))));
        if self.maybe {
            t.push(tag("maybe"));
        }
        // The concept's words, then its kind tag when it has one.
        let name = |n: &str| {
            let mut w = words(self.say(n));
            w.extend(self.kinds.get(n).map(|k| tag(k)));
            w
        };
        if let Some(s) = &self.subject {
            t.push(tag("subj"));
            t.extend(name(&s.name));
            if let Some(sense) = &s.sense {
                t.push(tag(&format!("sense={sense}")));
            }
        }
        if let Some(o) = &self.other {
            t.push(tag("other"));
            t.extend(name(&o.name));
        }
        if let Some(r) = &self.relation {
            t.push(tag(&format!("rel={r}{}", if self.incoming { "^-1" } else { "" })));
        }
        if let Some(y) = self.yes {
            t.push(tag(if y { "yes" } else { "no" }));
        }
        if let Some(p) = &self.parent {
            t.push(tag("parent"));
            t.extend(name(p));
        }
        for o in &self.objects {
            t.push(tag("obj"));
            if let Some(r) = &o.relation {
                t.push(tag(&format!("rel={r}")));
            }
            t.extend(name(&o.name));
            if let Some(v) = &o.via {
                t.push(tag(&format!("via={}", o.via_relation.as_deref().unwrap_or("depends"))));
                t.extend(name(v));
            }
            if let Some(l) = o.label {
                t.push(format!("{{credit{}}}", l + 1));
            }
        }
        for opt in &self.options {
            t.push(tag("option"));
            t.extend(words(opt));
        }
        t.push(tag("end"));
        t
    }
}

/// Lower-case names of the frame's enums, as serde writes them.
mod erased {
    pub trait Name {
        fn name(&self) -> String;
    }
    impl<T: serde::Serialize> Name for T {
        fn name(&self) -> String {
            serde_json::to_value(self).ok().and_then(|v| v.as_str().map(str::to_string)).unwrap_or_default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_and_round_trips() {
        let mut f = Frame::social(ReplyType::Answer);
        f.question = Question::UsedFor;
        f.subject = Some(Entity { name: "computer".into(), sense: None });
        f.relation = Some("UsedFor".into());
        f.objects = vec![Object { name: "work".into(), relation: None, via: None, via_relation: None, label: None }];
        f.slang = vec![Slang { said: "rig".into(), means: "computer".into() }];
        let t = f.encode().join(" ");
        assert_eq!(t, "<reply=answer> <q=used_for> <conf=plain> <subj> rig <rel=UsedFor> <obj> work <end>");
        let back: Frame = serde_json::from_str(&serde_json::to_string(&f).unwrap()).unwrap();
        assert_eq!(back, f);
        assert_eq!(f.concepts(), ["computer", "work"]);
    }
}
