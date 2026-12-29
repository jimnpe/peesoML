//! The common-sense seed pack (`data/common_sense_seed.toml`) as facts: each triple is
//! `cause Causes effect`, with the pack's own explanation. A triple answers a question when
//! enough of its tokens appear among the question's words (after the pack's own bindings,
//! such as "laptop" → "bottleneck"); the share needed is set on the dev list.

use crate::roles::Role;
use std::collections::HashSet;
use std::io;
use std::path::Path;

use codec_lang::seed::{SeedGraphSpec, SeedTriple};
use storage_mmap::Relation;

use crate::fact::Fact;

/// Seed edges are compiled at Q15 16,384 (`peeso-cli compile-base`): weight 5.0.
const SEED_WEIGHT: f32 = 16_384.0 / 3_276.8;
pub const SEED_CREDIT: &str = "the peesoML common-sense seed pack (data/common_sense_seed.toml)";

pub struct SeedPack {
    spec: SeedGraphSpec,
}

fn name(raw: &str) -> String {
    raw.replace('_', " ")
}

impl SeedPack {
    pub fn open(path: &Path) -> io::Result<Self> {
        Ok(Self { spec: SeedGraphSpec::from_file(path)? })
    }

    pub fn len(&self) -> usize {
        self.spec.triples.len()
    }

    pub fn is_empty(&self) -> bool {
        self.spec.triples.is_empty()
    }

    /// The question's words, each with its binding in the pack (if any).
    fn words(&self, question: &str) -> HashSet<String> {
        let mut out = HashSet::new();
        for w in question.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()) {
            let w = w.to_lowercase();
            if let Some(b) = self.spec.pack.bindings.get(&w) {
                out.insert(b.clone());
            }
            out.insert(w);
        }
        out
    }

    fn fact(t: &SeedTriple, matched: f32, incoming: bool) -> Fact {
        Fact {
            role: Role::Definition,
            from: name(&t.cause),
            relation: Relation::Causes,
            to: name(&t.effect),
            incoming,
            weight: SEED_WEIGHT,
            sources: 1,
            credits: vec![SEED_CREDIT.to_string()],
            text: Some(t.response.clone()),
            matched,
            sense: 0,
            ids: (0, 0),
        }
    }

    /// Triples sharing at least one token with the question, with the share matched; best
    /// first. `incoming` marks them as causes of what was asked about.
    pub fn matches(&self, question: &str, incoming: bool) -> Vec<Fact> {
        let words = self.words(question);
        let mut out: Vec<Fact> = self
            .spec
            .triples
            .iter()
            .filter_map(|t| {
                let hit = t.tokens.iter().filter(|k| words.contains(&k.to_lowercase())).count();
                (hit > 0).then(|| Self::fact(t, hit as f32 / t.tokens.len().max(1) as f32, incoming))
            })
            .collect();
        out.sort_by(|a, b| b.matched.total_cmp(&a.matched));
        out
    }

    /// Triples whose cause (or, `incoming`, effect) is named exactly `phrase`.
    pub fn named(&self, phrase: &str, incoming: bool) -> Vec<Fact> {
        self.spec
            .triples
            .iter()
            .filter(|t| name(if incoming { &t.effect } else { &t.cause }) == phrase)
            .map(|t| Self::fact(t, 1.0, incoming))
            .collect()
    }
}
