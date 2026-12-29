//! The Linked Open Data image (`peeso-cli compile-lod`) as facts. Names come from the
//! `rdfs:label` realizations in `<image>.lang` ("Class (http://...#Class)"); edges keep the
//! compiler's predicate weights, which say what they were: `rdf:type`, `rdfs:subClassOf` and
//! `skos:broader` (IsA), `owl:sameAs` (Synonym), `owl:disjointWith`/`differentFrom`
//! (DistinctFrom). Label links are not facts.

use crate::roles::{Role, Roles};
use std::collections::HashMap;
use fs_err as fs;
use std::io;
use std::path::Path;

use storage_mmap::{HdcMmap, Relation};

use crate::fact::Fact;
use crate::graph::load_source;

const Q15_PER_WEIGHT: f32 = 3_276.8;

fn relation_of(weight_q15: i16) -> Option<Relation> {
    match weight_q15 {
        24_576 => Some(Relation::IsA),
        32_767 => Some(Relation::Synonym),
        -24_576 => Some(Relation::DistinctFrom),
        _ => None, // 26_214: label link
    }
}

pub struct Lod {
    mmap: HdcMmap,
    names: HashMap<u64, String>,
    by_name: HashMap<String, Vec<u32>>,
    pub source: String,
    /// What `data/sources.tsv` says its facts are good for.
    roles: Roles,
}

impl Lod {
    pub fn open(image: &Path) -> io::Result<Self> {
        let mmap = HdcMmap::open(image)?;
        let index: HashMap<u64, u32> = mmap.metas().iter().enumerate().map(|(i, m)| (m.concept_id, i as u32)).collect();
        let mut names = HashMap::new();
        let lang = fs::read_to_string(format!("{}.lang", image.display())).unwrap_or_default();
        for line in lang.lines() {
            let Some(rest) = line.strip_prefix("realize ") else { continue };
            let Some((id, text)) = rest.split_once(" [text] => \"") else { continue };
            let (Ok(id), Some((label, _uri))) = (id.parse::<u64>(), text.trim_end_matches('"').rsplit_once(" (")) else { continue };
            names.insert(id, label.trim().to_string());
        }
        let mut by_name: HashMap<String, Vec<u32>> = HashMap::new();
        for (id, label) in &names {
            let Some(&i) = index.get(id) else { continue };
            // A label node only links back to its subject; it is not a concept of its own.
            let edges = mmap.edges_for_node(i as usize);
            if !edges.is_empty() && edges.iter().all(|e| relation_of(e.weight_q15).is_none()) {
                continue;
            }
            by_name.entry(label.to_lowercase()).or_default().push(i);
        }
        let source = load_source(image);
        let roles = crate::credits::roles(&source).unwrap_or_else(|| Roles::only(Role::Detail));
        Ok(Self { mmap, names, by_name, source, roles })
    }

    fn name_at(&self, idx: usize) -> Option<&str> {
        self.mmap.metas().get(idx).and_then(|m| self.names.get(&m.concept_id)).map(String::as_str)
    }

    fn fact(&self, from: &str, relation: Relation, to: &str, w: i16, incoming: bool) -> Fact {
        Fact {
            role: self.roles.of(&self.source, relation),
            from: from.to_lowercase(),
            relation,
            to: to.to_lowercase(),
            incoming,
            weight: f32::from(w).abs() / Q15_PER_WEIGHT,
            sources: 1,
            credits: vec![self.source.clone()],
            text: None,
            matched: 1.0,
            sense: 0,
            ids: (0, 0),
        }
    }

    /// Facts about the concept labelled `phrase`, outgoing or incoming, of `relations`.
    pub fn facts(&self, phrase: &str, relations: &[Relation], incoming: bool) -> Vec<Fact> {
        let Some(nodes) = self.by_name.get(phrase) else { return Vec::new() };
        let mut out = Vec::new();
        for &n in nodes {
            if !incoming {
                for e in self.mmap.edges_for_node(n as usize) {
                    if let (Some(r), Some(to)) = (relation_of(e.weight_q15), self.name_at(e.target_idx as usize))
                        && relations.contains(&r)
                    {
                        out.push(self.fact(phrase, r, to, e.weight_q15, false));
                    }
                }
                continue;
            }
            for (from_idx, _) in self.mmap.metas().iter().enumerate() {
                for e in self.mmap.edges_for_node(from_idx) {
                    if e.target_idx == n
                        && let (Some(r), Some(from)) = (relation_of(e.weight_q15), self.name_at(from_idx))
                        && relations.contains(&r)
                    {
                        out.push(self.fact(from, r, phrase, e.weight_q15, true));
                    }
                }
            }
        }
        out
    }
}
