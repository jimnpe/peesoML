//! A fact as answers use it: names, relation, direction, confidence and where it came from.
//! Facts from different sources that say the same thing are merged and their sources added up.

use std::collections::HashMap;

use storage_mmap::Relation;

use crate::roles::Role;

#[derive(Clone, Debug, PartialEq)]
pub struct Fact {
    pub from: String,
    pub relation: Relation,
    pub to: String,
    /// Found by following the relation backwards (`from` is the answer, `to` the subject).
    pub incoming: bool,
    /// Stored weight (ConceptNet units, ≤ 10; other images on the same Q15 scale).
    pub weight: f32,
    /// Distinct sources that agree (contributors for ConceptNet; 1 per other image).
    pub sources: u32,
    /// Dataset credit, one entry per contributing dataset or image.
    pub credits: Vec<String>,
    /// A seed-pack fact's own explanation, shown instead of a template.
    pub text: Option<String>,
    /// Share of a seed-pack fact's tokens found in the question (1 for graph facts).
    pub matched: f32,
    /// WordNet senses of the subject in this fact (bits of its graph's sense table; 0 = untagged).
    pub sense: u64,
    /// (from, to) concept ids in their graph image (0 for facts from other sources).
    pub ids: (u64, u64),
    /// What the fact is good for, as its source declares it.
    pub role: Role,
}

impl Fact {
    /// The name the answer is about to show (the end that is not the subject).
    pub fn answer(&self) -> &str {
        if self.incoming { &self.from } else { &self.to }
    }

    /// How sure the answer is: the stored weight, scaled by how well a seed fact matched.
    pub fn confidence(&self) -> f32 {
        self.weight * self.matched
    }

    /// Support for the relative cut-off: confidence times agreeing sources.
    pub fn support(&self) -> f32 {
        self.confidence() * self.sources as f32
    }
}

/// Merges facts with the same (from, relation, to), keeping the first's order and text:
/// sources from a source not yet credited add up (the same source found twice counts once),
/// credits are pooled, the highest weight and match count.
pub fn merge(facts: Vec<Fact>) -> Vec<Fact> {
    let mut out: Vec<Fact> = Vec::new();
    let mut at: HashMap<(String, u8, String, bool), usize> = HashMap::new();
    for f in facts {
        let key = (f.from.to_lowercase(), f.relation as u8, f.to.to_lowercase(), f.incoming);
        match at.get(&key) {
            Some(&i) => {
                let g = &mut out[i];
                if f.credits.iter().any(|c| !g.credits.contains(c)) {
                    g.sources += f.sources;
                }
                g.weight = g.weight.max(f.weight);
                g.matched = g.matched.max(f.matched);
                g.role = g.role.max(f.role);
                for c in f.credits {
                    if !g.credits.contains(&c) {
                        g.credits.push(c);
                    }
                }
                if g.text.is_none() {
                    g.text = f.text;
                }
            }
            None => {
                at.insert(key, out.len());
                out.push(f);
            }
        }
    }
    out
}

/// Ranks by the relation's place in `priority` (relation and direction), then by agreeing
/// sources, then by confidence, then by name. Facts whose relation is not listed are dropped,
/// as are facts about a thing and itself ("Class IsA Class"), and only the first fact per
/// shown name is kept.
pub fn rank(facts: Vec<Fact>, priority: &[(Relation, bool)]) -> Vec<Fact> {
    let place = |f: &Fact| priority.iter().position(|&(r, inc)| r == f.relation && inc == f.incoming);
    let mut v: Vec<(usize, Fact)> = facts
        .into_iter()
        .filter(|f| !f.from.eq_ignore_ascii_case(&f.to))
        .filter_map(|f| place(&f).map(|p| (p, f)))
        .collect();
    v.sort_by(|(pa, a), (pb, b)| {
        pa.cmp(pb)
            .then(b.sources.cmp(&a.sources))
            .then(b.confidence().total_cmp(&a.confidence()))
            .then(a.answer().cmp(b.answer()))
    });
    let mut seen = std::collections::HashSet::new();
    v.into_iter().map(|(_, f)| f).filter(|f| seen.insert((f.answer().to_lowercase(), f.text.clone()))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn f(to: &str, r: Relation, sources: u32, w: f32) -> Fact {
        Fact { from: "cat".into(), relation: r, to: to.into(), incoming: false, weight: w, sources, credits: vec![format!("d{sources}")], text: None, matched: 1.0, sense: 0, ids: (0, 0), role: Role::default() }
    }

    #[test]
    fn ranks_by_relation_then_sources_then_weight_and_merges() {
        let facts = merge(vec![
            f("woman", Relation::IsA, 1, 2.0),
            f("furry", Relation::HasProperty, 9, 6.0),
            f("pet", Relation::IsA, 5, 3.0),
            f("pet", Relation::IsA, 2, 4.0),
            f("animal", Relation::IsA, 5, 2.5),
        ]);
        let ranked = rank(facts, &[(Relation::IsA, false), (Relation::HasProperty, false)]);
        let names: Vec<&str> = ranked.iter().map(Fact::answer).collect();
        assert_eq!(names, ["pet", "animal", "woman", "furry"]);
        assert_eq!((ranked[0].sources, ranked[0].weight, ranked[0].credits.len()), (7, 4.0, 2));
    }
}
