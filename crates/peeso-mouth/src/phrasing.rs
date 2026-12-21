//! Phrasing variants (`data/mouth/phrasing.lang`): several ways to say each kind of frame, used
//! to generate training sentences from the base graph. Picked with a fixed seed, so a build
//! is reproducible.

use std::collections::HashMap;
use std::io;
use std::path::Path;

use crate::frame::{Confidence, Frame, Question};
use crate::surface::{Articles, article};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Count {
    One,
    Many,
    Any,
}

#[derive(Clone, Debug, Default)]
pub struct Variants {
    by_key: HashMap<String, Vec<(Count, String)>>,
}

/// A small deterministic generator (xorshift64*), seeded per frame.
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Self(seed | 1)
    }
    pub fn step(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    pub fn below(&mut self, n: usize) -> usize {
        (self.step() % n.max(1) as u64) as usize
    }
}

/// FNV-1a, for seeds and the held-out split.
pub fn fnv(s: &str) -> u64 {
    s.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3))
}

pub fn capitalise(s: &str) -> String {
    let mut c = s.chars();
    c.next().map_or(String::new(), |f| f.to_uppercase().chain(c).collect())
}

/// "a", "a and b", "a, b and c" (or "or").
pub fn join(items: &[String], word: &str) -> String {
    match items {
        [] => String::new(),
        [one] => one.clone(),
        [init @ .., last] => format!("{} {word} {last}", init.join(", ")),
    }
}

impl Variants {
    pub fn parse(text: &str) -> Result<Self, String> {
        let mut v = Self::default();
        for (n, line) in text.lines().enumerate() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') || line.starts_with("lang") {
                continue;
            }
            let bad = || format!("line {}: expected `variant <key> one|many|any => \"...\"`", n + 1);
            let (head, body) = line.split_once("=>").ok_or_else(bad)?;
            let body = body.trim();
            let body = body.strip_prefix('"').and_then(|b| b.strip_suffix('"')).ok_or_else(bad)?;
            let count = match head.split_whitespace().collect::<Vec<_>>()[..] {
                ["variant", _, "one"] => Count::One,
                ["variant", _, "many"] => Count::Many,
                ["variant", _, "any"] => Count::Any,
                _ => return Err(bad()),
            };
            let key = head.split_whitespace().nth(1).unwrap_or("").to_string();
            v.by_key.entry(key).or_default().push((count, body.to_string()));
        }
        Ok(v)
    }

    pub fn load(path: &Path) -> io::Result<Self> {
        Self::parse(&std::fs::read_to_string(path)?).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, format!("{}: {e}", path.display())))
    }

    pub fn get(&self, key: &str, objects: usize) -> Vec<&str> {
        let fits = |c: &Count| match c {
            Count::One => objects == 1,
            Count::Many => objects > 1,
            Count::Any => true,
        };
        self.by_key.get(key).map(|v| v.iter().filter(|(c, _)| fits(c)).map(|(_, b)| b.as_str()).collect()).unwrap_or_default()
    }

    /// The variant key for a frame (the most specific one that has variants).
    pub fn key(&self, f: &Frame) -> Option<String> {
        let rel = format!("{}{}", f.relation.as_deref()?, if f.incoming { "^-1" } else { "" });
        let n = f.objects.len();
        let keys = match (f.question, f.confidence) {
            (Question::IsProperty, _) => vec![format!("is_property.{}", if f.yes? { "yes" } else { "no" })],
            (Question::Common, _) => vec![format!("common.{rel}")],
            (Question::WhatIf, _) => {
                let (d, t) = (f.objects.iter().any(|o| o.via.is_none()), f.objects.iter().any(|o| o.via.is_some()));
                vec![format!("what_if.{}", match (d, t) { (true, true) => "both", (true, false) => "direct", _ => "indirect" })]
            }
            (_, Confidence::Probably) => vec![format!("{rel}@probably")],
            _ => vec![rel],
        };
        keys.into_iter().find(|k| !self.get(k, n).is_empty())
    }
}

/// Fills one variant; `None` when it needs an article nobody knows.
pub fn fill(body: &str, f: &Frame, articles: &Articles, and: &str) -> Option<String> {
    let with = |name: &str| -> Option<String> {
        let said = f.say(name);
        let a = if said != name { "" } else { article(articles, name)? };
        Some(if a.is_empty() { said.to_string() } else { format!("{a} {said}") })
    };
    let names = |via: bool| f.objects.iter().filter(|o| o.via.is_some() == via).map(|o| f.say(&o.name).to_string()).collect::<Vec<_>>();
    let objects: Vec<String> = f.objects.iter().map(|o| f.say(&o.name).to_string()).collect();
    let through: Vec<String> = f.objects.iter().filter_map(|o| Some(format!("{} (through {})", f.say(&o.name), f.say(o.via.as_deref()?)))).collect();
    let x = f.subject.as_ref().map_or("", |s| f.say(&s.name)).to_string();
    let y = f.other.as_ref().map_or("", |s| f.say(&s.name)).to_string();
    let mut out = body.to_string();
    let mut put = |ph: &str, v: Option<String>| -> Option<()> {
        if out.contains(ph) {
            out = out.replace(ph, &v?);
        }
        Some(())
    };
    let subj = f.subject.as_ref().map(|s| s.name.clone()).unwrap_or_default();
    put("{S}", with(&subj).map(|s| capitalise(&s)))?;
    put("{s}", with(&subj))?;
    put("{X}", Some(capitalise(&x)))?;
    put("{x}", Some(x))?;
    put("{alist}", f.objects.iter().map(|o| with(&o.name)).collect::<Option<Vec<_>>>().map(|v| join(&v, and)))?;
    put("{orlist}", Some(join(&objects, "or")))?;
    put("{list}", Some(join(&objects, and)))?;
    put("{ay}", f.other.as_ref().and_then(|o| with(&o.name)))?;
    put("{y}", Some(y))?;
    // An IsA parent is a kind of thing: "a"/"an" by its first letter unless writers use one.
    let parent = f.parent.as_deref().map(|p| match article(articles, p) {
        Some(a) if !a.is_empty() => format!("{a} {p}"),
        _ => format!("{} {p}", if p.starts_with(['a', 'e', 'i', 'o', 'u']) { "an" } else { "a" }),
    });
    put("{ap}", parent)?;
    put("{p}", f.parent.clone())?;
    put("{d}", Some(join(&names(false), and)))?;
    put("{t}", Some(join(&through, and)))?;
    // A sentence that starts with a list ("{list} can cause {x}.") starts with a capital.
    Some(capitalise(&out))
}

/// A why reply: one sentence per chain, each ending with its credit marker, after the unsure
/// line when there are several chains.
fn why(v: &Variants, f: &Frame, rng: &mut Rng) -> Option<String> {
    let pick = |rng: &mut Rng, key: &str| -> Option<String> {
        let b = v.get(key, 1);
        (!b.is_empty()).then(|| b[rng.below(b.len())].to_string())
    };
    let x = f.subject.as_ref().map(|s| f.say(&s.name).to_string())?;
    let mut parts = Vec::new();
    if f.objects.len() > 1 {
        parts.push(pick(rng, "why@unsure")?);
    }
    for o in &f.objects {
        let rel = o.relation.as_deref().or(f.relation.as_deref())?;
        let step = pick(rng, if rel == "HasPrerequisite" { "why.needs" } else { "why.step" })?;
        let mut s = step.replace("{x}", &x).replace("{c}", f.say(&o.name));
        if let Some(via) = &o.via {
            let then = pick(rng, if o.via_relation.as_deref() == Some("HasPrerequisite") { "why.then_needs" } else { "why.then" })?;
            s.push_str(&then.replace("{c}", f.say(via)));
        }
        let mark = o.label.map(|l| format!(" {{credit{}}}", l + 1)).unwrap_or_default();
        parts.push(format!("{}.{mark}", capitalise(&s)));
    }
    Some(parts.join(" "))
}

/// Up to `n` different sentences for a frame, deterministic for the seed.
pub fn realise(v: &Variants, f: &Frame, articles: &Articles, seed: u64, n: usize) -> Vec<String> {
    if f.question == Question::Why {
        let mut rng = Rng::new(seed);
        let mut out: Vec<String> = Vec::new();
        for _ in 0..n * 3 {
            if let Some(s) = why(v, f, &mut rng)
                && !out.contains(&s)
            {
                out.push(s);
            }
            if out.len() == n {
                break;
            }
        }
        return out;
    }
    let Some(key) = v.key(f) else { return Vec::new() };
    let bodies = v.get(&key, f.objects.len());
    let mut rng = Rng::new(seed);
    let mut order: Vec<usize> = (0..bodies.len()).collect();
    for i in (1..order.len()).rev() {
        order.swap(i, rng.below(i + 1));
    }
    let mut out: Vec<String> = Vec::new();
    for i in order {
        if let Some(s) = fill(bodies[i], f, articles, "and")
            && !out.contains(&s)
        {
            out.push(s);
        }
        if out.len() == n {
            break;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frame::{Entity, Object, ReplyType};
    use crate::surface::ArticleCounts;

    #[test]
    fn realises_varied_sentences() {
        let v = Variants::parse("variant UsedFor any => \"{S} is used for {list}.\"\nvariant UsedFor any => \"People use {s} for {list}.\"\nvariant UsedFor one => \"{X}: {list}.\"\n").unwrap();
        let mut f = Frame::social(ReplyType::Answer);
        f.question = Question::UsedFor;
        f.subject = Some(Entity { name: "firewall".into(), sense: None });
        f.relation = Some("UsedFor".into());
        f.objects = vec![Object { name: "blocking unwanted connections".into(), relation: None, via: None, via_relation: None, label: None }; 2];
        f.objects[1].name = "filtering traffic".into();
        let mut a = Articles::new();
        a.insert("firewall".into(), ArticleCounts { a: 3, an: 0, bare: 1 });
        let mut got = realise(&v, &f, &a, 7, 5);
        got.sort();
        assert_eq!(got, ["A firewall is used for blocking unwanted connections and filtering traffic.", "People use a firewall for blocking unwanted connections and filtering traffic."]);
        a.clear();
        assert!(realise(&v, &f, &a, 7, 5).is_empty(), "no article known, no {{S}} variant");
    }
}
