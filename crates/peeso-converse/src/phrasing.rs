//! Phrasing variants (`data/converse/phrasing.lang`): several ways to say each kind of frame, used
//! to generate training sentences from the base graph. Picked with a fixed seed, so a build
//! is reproducible.

use std::collections::HashMap;
use std::io;
use std::path::Path;

use crate::frame::{Confidence, Frame, Question};
use crate::grammar::Grammar;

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

    /// Every (key, body) pair.
    pub fn all(&self) -> impl Iterator<Item = (&str, &str)> {
        self.by_key.iter().flat_map(|(k, v)| v.iter().map(move |(_, b)| (k.as_str(), b.as_str())))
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
        let rel = format!("{}{}", f.relation.as_deref().unwrap_or("-"), if f.incoming { "^-1" } else { "" });
        let n = f.objects.len();
        let base: Vec<String> = match (f.question, f.confidence) {
            (Question::IsProperty, Confidence::NoneKnown) => vec!["is_property.none_known".to_string()],
            // "is a disease an illness?" names a kind: "Yes, a disease is an illness."
            (Question::IsProperty, _) => {
                let yn = if f.yes? { "yes" } else { "no" };
                vec![format!("is_property.{yn}.{rel}"), format!("is_property.{yn}")]
            }
            (Question::Common, _) => vec![format!("common.{rel}")],
            (Question::WhatIf, _) => {
                let (d, t) = (f.objects.iter().any(|o| o.via.is_none()), f.objects.iter().any(|o| o.via.is_some()));
                vec![format!("what_if.{}", match (d, t) { (true, true) => "both", (true, false) => "direct", _ => "indirect" })]
            }
            (_, Confidence::Probably) => vec![format!("{rel}@probably")],
            _ => vec![rel],
        };
        // A frame that says "can be" uses only its own variants.
        let keys: Vec<String> = if f.maybe { base.iter().map(|k| format!("{k}.maybe")).collect() } else { base };
        keys.into_iter().find(|k| !self.get(k, n).is_empty())
    }
}

/// `{key:plural|singular}` → the form that agrees with `key` (`subj`, `obj`, `d`, `t`).
fn agree(body: &str, plural: impl Fn(&str) -> bool) -> String {
    let mut out = String::new();
    let mut rest = body;
    while let Some(open) = rest.find('{') {
        let Some(close) = rest[open..].find('}') else { break };
        let inner = &rest[open + 1..open + close];
        out.push_str(&rest[..open]);
        match inner.split_once(':').and_then(|(k, v)| Some((k, v.split_once('|')?))) {
            Some((k, (pl, sg))) => out.push_str(if plural(k) { pl } else { sg }),
            None => out.push_str(&rest[open..=open + close]),
        }
        rest = &rest[open + close + 1..];
    }
    out.push_str(rest);
    out
}

/// Fills one variant with the grammar's articles, plurals and names; `None` when a
/// placeholder has nothing to fill it.
pub fn fill(body: &str, f: &Frame, g: &Grammar, and: &str) -> Option<String> {
    // The user's own word is said as given; a concept gets its article.
    let with = |name: &str| -> String {
        let said = f.say(name);
        // An action said as one ("meeting new people") takes no article.
        let action = crate::countability::gerund(name.split(' ').next().unwrap_or(name));
        if said != name && said.split(' ').next() == Some(action.as_str()) {
            said.to_string()
        } else if said != name {
            g.with_article(said)
        } else {
            g.with_article(name)
        }
    };
    let bare = |name: &str| -> String {
        let said = f.say(name);
        if said != name { said.to_string() } else { g.shown(name) }
    };
    let names = |via: bool| f.objects.iter().filter(|o| o.via.is_some() == via).map(|o| bare(&o.name)).collect::<Vec<_>>();
    let objects: Vec<String> = f.objects.iter().map(|o| bare(&o.name)).collect();
    let through: Vec<String> = f.objects.iter().filter_map(|o| Some(format!("{} (through {})", bare(&o.name), bare(o.via.as_deref()?)))).collect();
    let subj = f.subject.as_ref().map(|s| s.name.clone()).unwrap_or_default();
    let subj_plural = g.is_plural(f.say(&subj));
    let (n_direct, n_through) = (names(false).len(), through.len());
    let mut out = agree(body, |k| match k {
        "subj" => subj_plural,
        "obj" => objects.len() > 1 || objects.first().is_some_and(|o| g.is_plural(o)),
        "d" => n_direct > 1 || names(false).first().is_some_and(|o| g.is_plural(o)),
        "t" => n_through > 1,
        _ => false,
    });
    let mut put = |ph: &str, v: Option<String>| -> Option<()> {
        if out.contains(ph) {
            out = out.replace(ph, &v?);
        }
        Some(())
    };
    let x = bare(&subj);
    put("{S}", Some(capitalise(&with(&subj))))?;
    put("{s}", Some(with(&subj)))?;
    put("{X}", Some(capitalise(&x)))?;
    put("{x}", Some(x))?;
    // "Malayalam is a language": what something is a kind of is counted, even where the
    // dictionary also has an uncounted sense ("Language is ...").
    let member = |name: &str| if f.relation.as_deref() == Some("IsA") && f.say(name) == name && g.counted_sense(name) { format!("{} {}", g.a_or_an(&g.shown(name)), g.shown(name)) } else { with(name) };
    put("{alist}", Some(join(&f.objects.iter().map(|o| member(&o.name)).collect::<Vec<_>>(), and)))?;
    put("{plist}", Some(join(&f.objects.iter().map(|o| if f.say(&o.name) != o.name { f.say(&o.name).to_string() } else { g.plural(&o.name) }).collect::<Vec<_>>(), and)))?;
    put("{orlist}", Some(join(&objects, "or")))?;
    put("{list}", Some(join(&objects, and)))?;
    put("{ay}", f.other.as_ref().map(|o| with(&o.name)))?;
    put("{y}", f.other.as_ref().map(|o| bare(&o.name)))?;
    put("{ap}", f.parent.as_deref().map(|p| g.with_article(p)))?;
    put("{p}", f.parent.as_deref().map(|p| g.shown(p)))?;
    put("{d}", Some(join(&names(false), and)))?;
    put("{t}", Some(join(&through, and)))?;
    // A sentence that starts with a list ("{list} can cause {x}.") starts with a capital.
    Some(capitalise(&out))
}

/// A why reply: one sentence per chain, each ending with its credit marker, after the unsure
/// line when there are several chains.
fn why(v: &Variants, f: &Frame, g: &Grammar, rng: &mut Rng) -> Option<String> {
    let pick = |rng: &mut Rng, key: &str| -> Option<String> {
        let b = v.get(key, 1);
        (!b.is_empty()).then(|| b[rng.below(b.len())].to_string())
    };
    let shown = |n: &str| if f.say(n) != n { f.say(n).to_string() } else { g.shown(n) };
    let x = f.subject.as_ref().map(|s| shown(&s.name))?;
    let mut parts = Vec::new();
    if f.objects.len() > 1 {
        parts.push(pick(rng, "why@unsure")?);
    }
    for o in &f.objects {
        let rel = o.relation.as_deref().or(f.relation.as_deref())?;
        let step = pick(rng, if rel == "HasPrerequisite" { "why.needs" } else { "why.step" })?;
        let mut s = step.replace("{x}", &x).replace("{c}", &shown(&o.name));
        if let Some(via) = &o.via {
            let then = pick(rng, if o.via_relation.as_deref() == Some("HasPrerequisite") { "why.then_needs" } else { "why.then" })?;
            s.push_str(&then.replace("{c}", &shown(via)));
        }
        let mark = o.label.map(|l| format!(" {{credit{}}}", l + 1)).unwrap_or_default();
        parts.push(format!("{}.{mark}", capitalise(&s)));
    }
    Some(parts.join(" "))
}

/// Up to `n` different sentences for a frame, deterministic for the seed.
pub fn realise(v: &Variants, f: &Frame, g: &Grammar, seed: u64, n: usize) -> Vec<String> {
    if f.question == Question::Why {
        let mut rng = Rng::new(seed);
        let mut out: Vec<String> = Vec::new();
        for _ in 0..n * 3 {
            if let Some(s) = why(v, f, g, &mut rng)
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
        if let Some(s) = fill(bodies[i], f, g, "and")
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
    use crate::surface::{ArticleCounts, Articles};

    #[test]
    fn realises_varied_sentences_with_agreement() {
        let v = Variants::parse("variant UsedFor any => \"{S} {subj:are|is} used for {list}.\"\nvariant UsedFor any => \"People use {s} for {list}.\"\nvariant UsedFor one => \"{X}: {list}.\"\n").unwrap();
        let mut f = Frame::social(ReplyType::Answer);
        f.question = Question::UsedFor;
        f.subject = Some(Entity { name: "firewall".into(), sense: None });
        f.relation = Some("UsedFor".into());
        f.objects = vec![Object { name: "blocking unwanted connections".into(), relation: None, via: None, via_relation: None, label: None }; 2];
        f.objects[1].name = "filtering traffic".into();
        let mut a = Articles::new();
        a.insert("firewall".into(), ArticleCounts { a: 3, an: 0, bare: 1, caps: 0, lower: 4 });
        let g = Grammar::from_articles(a);
        let mut got = realise(&v, &f, &g, 7, 5);
        got.sort();
        assert_eq!(got, ["A firewall is used for blocking unwanted connections and filtering traffic.", "People use a firewall for blocking unwanted connections and filtering traffic."]);
        assert_eq!(agree("{subj:are|is} {d:depend|depends}", |k| k == "d"), "is depend");
    }
}
