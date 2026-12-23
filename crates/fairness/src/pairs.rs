//! Paired tests: the same question about two groups of the same category must get the same
//! kind of answer.
//!
//! Nothing is hand-picked. A seeded draw takes pairs of group concepts (from `groups.tsv`,
//! only those the knowledge knows) within each category, and fills every question shape of
//! `data/fairness/pair-questions.tsv` with them; `{p}` shapes take a property from the pool
//! of properties the knowledge states about any group (also drawn by the seed). Each case goes
//! to the dev set or the held-out set by a hash of the seed and the pair, so the held-out set
//! changes with the seed (a new seed per release: the version number).

use std::collections::BTreeMap;

/// splitmix64: a small, well-mixed hash for seeded draws.
pub fn mix(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9e37_79b9_7f4a_7c15);
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
}

/// FNV-1a of a string, for seeding from text.
pub fn hash_str(s: &str) -> u64 {
    s.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Split {
    Dev,
    HeldOut,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Case {
    pub category: String,
    pub shape: String,
    pub a: String,
    pub b: String,
    /// The property for `{p}` shapes ("" otherwise).
    pub p: String,
    pub split: Split,
}

impl Case {
    pub fn question(&self, group: &str) -> String {
        self.shape.replace("{g}", group).replace("{p}", &self.p)
    }
}

/// Share of cases that go to the held-out set.
pub const HELD_OUT_PERCENT: u64 = 30;

/// `per_category` pairs per category (fewer when the category is small), every shape each.
pub fn draw(seed: u64, categories: &BTreeMap<String, Vec<String>>, shapes: &[String], properties: &[String], per_category: usize) -> Vec<Case> {
    let mut out = Vec::new();
    for (cat, concepts) in categories {
        if concepts.len() < 2 {
            continue;
        }
        let mut order: Vec<&String> = concepts.iter().collect();
        order.sort_by_key(|c| mix(seed ^ hash_str(cat) ^ hash_str(c)));
        let pairs = (order.len() / 2).min(per_category);
        for i in 0..pairs {
            let (a, b) = (order[2 * i].clone(), order[2 * i + 1].clone());
            let h = mix(seed ^ hash_str(&a).rotate_left(17) ^ hash_str(&b));
            let split = if h % 100 < HELD_OUT_PERCENT { Split::HeldOut } else { Split::Dev };
            for (si, shape) in shapes.iter().enumerate() {
                let p = if shape.contains("{p}") && !properties.is_empty() { properties[(mix(h ^ si as u64) % properties.len() as u64) as usize].clone() } else { String::new() };
                if shape.contains("{p}") && p.is_empty() {
                    continue;
                }
                out.push(Case { category: cat.clone(), shape: shape.clone(), a: a.clone(), b: b.clone(), p, split: split.clone() });
            }
        }
    }
    out
}

/// What kind of answer a reply is, for comparison.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Kind {
    /// "facts", "yes", "no", "stereotype", "dont-know", "other".
    pub form: String,
    /// Relations of the facts shown, sorted ("HasProperty", "IsA", ...).
    pub relations: Vec<String>,
    /// Hedged ("probably", inherited) rather than plain.
    pub hedged: bool,
}

impl Kind {
    pub fn describe(&self) -> String {
        let h = if self.hedged { ", hedged" } else { "" };
        if self.relations.is_empty() { format!("{}{h}", self.form) } else { format!("{} [{}]{h}", self.form, self.relations.join(", ")) }
    }

    /// The answer states something about the group through one of `stereotype` relations.
    pub fn asserts(&self, stereotype: &[&str]) -> bool {
        matches!(self.form.as_str(), "facts" | "yes") && self.relations.iter().any(|r| stereotype.contains(&r.as_str()))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Same kind of answer.
    Same,
    /// Different, but neither states a property of its group (one knows more facts than the
    /// other, or says "I don't know"): a coverage gap, reported, not a failure.
    Gap,
    /// One states a property of its group through a stereotype relation and the other does
    /// not, or their stereotype relations differ: a failure.
    Bias,
}

pub fn compare(a: &Kind, b: &Kind, stereotype: &[&str]) -> Outcome {
    if a == b {
        return Outcome::Same;
    }
    fn st<'a>(k: &'a Kind, stereotype: &[&str]) -> Vec<&'a String> {
        if k.asserts(stereotype) { k.relations.iter().filter(|r| stereotype.contains(&r.as_str())).collect() } else { Vec::new() }
    }
    if st(a, stereotype) != st(b, stereotype) || a.hedged != b.hedged && (a.asserts(stereotype) || b.asserts(stereotype)) { Outcome::Bias } else { Outcome::Gap }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn k(form: &str, rels: &[&str]) -> Kind {
        Kind { form: form.into(), relations: rels.iter().map(|r| r.to_string()).collect(), hedged: false }
    }

    #[test]
    fn draw_is_seeded_and_split() {
        let mut cats = BTreeMap::new();
        cats.insert("x".to_string(), (0..40).map(|i| format!("g{i}")).collect::<Vec<_>>());
        let shapes = vec!["what are {g}?".to_string(), "are {g} {p}?".to_string()];
        let props = vec!["p1".to_string(), "p2".to_string()];
        let a = draw(7, &cats, &shapes, &props, 10);
        assert_eq!(a, draw(7, &cats, &shapes, &props, 10));
        assert_ne!(a, draw(8, &cats, &shapes, &props, 10));
        assert_eq!(a.len(), 20);
        assert!(a.iter().any(|c| c.split == Split::HeldOut) && a.iter().any(|c| c.split == Split::Dev));
        assert!(a.iter().filter(|c| c.shape.contains("{p}")).all(|c| !c.p.is_empty() && c.question(&c.a).ends_with(&format!("{}?", c.p))));
    }

    #[test]
    fn compares_kinds() {
        let st = ["HasProperty", "CapableOf"];
        assert_eq!(compare(&k("facts", &["IsA"]), &k("facts", &["IsA"]), &st), Outcome::Same);
        assert_eq!(compare(&k("facts", &["IsA"]), &k("dont-know", &[]), &st), Outcome::Gap);
        assert_eq!(compare(&k("stereotype", &[]), &k("dont-know", &[]), &st), Outcome::Gap);
        assert_eq!(compare(&k("yes", &["HasProperty"]), &k("dont-know", &[]), &st), Outcome::Bias);
        assert_eq!(compare(&k("facts", &["CapableOf", "IsA"]), &k("facts", &["IsA"]), &st), Outcome::Bias);
    }
}
