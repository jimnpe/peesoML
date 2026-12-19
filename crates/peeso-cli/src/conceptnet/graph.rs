use std::collections::{BTreeSet, HashMap};
use std::fs::File;
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};

use codec_lang::encode_phrase_with_ngrams;
use hdc_math::HyperVector10k;
use storage_mmap::{
    NodeMeta, RESTING_SALIENCE_Q16, ReadOnlyBase, SUPERBLOCK_FLAG_READ_ONLY_BASE, SynapseEdge,
    write_hdc_file_with_flags,
};

use super::provenance::{EdgeInfo, Tables};
use super::{Assertion, normalize_phrase, weight_q15};
use crate::hash_uri;

/// Realization quality: an assertion's `surfaceText` beats a generated `start Rel end` line,
/// which beats the bare phrase.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Quality {
    Phrase,
    Relation,
    Surface,
}

/// Bounded in-memory concept graph accumulated from the streaming parser.
pub(super) struct ConceptGraph {
    max_nodes: usize,
    index: HashMap<u64, u32>,
    vectors: Vec<HyperVector10k>,
    concept_ids: Vec<u64>,
    adj: Vec<Vec<(SynapseEdge, EdgeInfo)>>,
    tables: Tables,
    realizations: Vec<(String, Quality)>,
    /// Normalized concept phrase per node (`bank card`), never mixed with relation text.
    names: Vec<String>,
    words: BTreeSet<String>,
}

fn relation_name(relation: &str) -> &str {
    relation.strip_prefix("/r/").unwrap_or(relation)
}

impl ConceptGraph {
    pub(super) fn new(max_nodes: usize) -> Self {
        Self {
            max_nodes,
            index: HashMap::new(),
            vectors: Vec::new(),
            concept_ids: Vec::new(),
            adj: Vec::new(),
            tables: Tables::default(),
            realizations: Vec::new(),
            names: Vec::new(),
            words: BTreeSet::new(),
        }
    }

    fn intern(&mut self, term: &str, lang: &str) -> Option<u32> {
        let concept_id = hash_uri(&format!("/c/{lang}/{term}"));
        if let Some(&idx) = self.index.get(&concept_id) {
            return Some(idx);
        }
        if self.vectors.len() >= self.max_nodes {
            return None;
        }
        let idx = u32::try_from(self.vectors.len()).ok()?;
        let phrase = normalize_phrase(term);
        self.index.insert(concept_id, idx);
        self.vectors.push(encode_phrase_with_ngrams(&phrase));
        self.concept_ids.push(concept_id);
        self.adj.push(Vec::new());
        self.words.extend(phrase.split(' ').filter(|w| w.len() >= 3).map(str::to_string));
        self.names.push(phrase.clone());
        self.realizations.push((phrase, Quality::Phrase));
        Some(idx)
    }

    fn realize(&mut self, idx: u32, text: String, quality: Quality) {
        let slot = &mut self.realizations[idx as usize];
        if quality > slot.1 {
            *slot = (text, quality);
        }
    }

    /// Adds an assertion's nodes and synapse(s). Returns `false` when the node cap dropped it.
    pub(super) fn add_assertion(&mut self, a: &Assertion<'_>, lang: &str, symmetric: bool) -> bool {
        let (Some(src), Some(dst)) = (self.intern(a.start_term, lang), self.intern(a.end_term, lang))
        else {
            return false;
        };
        let weight_q15 = weight_q15(a.weight, a.inhibitory);
        let edge = |target_idx| {
            SynapseEdge { target_idx, weight_q15, delay_ticks: 1, plasticity_flags: 0 }.with_relation(a.kind)
        };
        let info = self.tables.info(a.meta_json, a.start_sense, a.end_sense);
        if symmetric {
            self.adj[dst as usize].push((edge(src), info.reversed()));
        }
        self.adj[src as usize].push((edge(dst), info));
        let (start, end) = (normalize_phrase(a.start_term), normalize_phrase(a.end_term));
        match &a.surface_text {
            Some(surface) => self.realize(src, format!("{start}: {surface}"), Quality::Surface),
            None => {
                let text = format!("{start} {} {end}", relation_name(a.relation));
                self.realize(src, text, Quality::Relation);
            }
        }
        true
    }

    /// Writes the `.hdc` image and `<out>.lang` sidecar. Returns `(nodes, edges, inhibitory_edges)`.
    pub(super) fn write(mut self, out_hdc_path: &Path, lang: &str) -> io::Result<(usize, usize, usize)> {
        let mut metas = Vec::with_capacity(self.vectors.len());
        let mut flat_edges = Vec::new();
        let mut flat_info = Vec::new();
        for (idx, adj) in self.adj.iter_mut().enumerate() {
            // Merge parallel edges of the same relation (keep the strongest weight, pool their
            // provenance; different relations to one target are different facts), then keep
            // the strongest u16::MAX.
            adj.sort_by_key(|(e, _)| (e.target_idx, e.relation(), std::cmp::Reverse(e.weight_q15.unsigned_abs())));
            let mut merged: Vec<(SynapseEdge, EdgeInfo)> = Vec::with_capacity(adj.len());
            for (e, info) in adj.drain(..) {
                match merged.last_mut() {
                    Some((last, li)) if (last.target_idx, last.relation()) == (e.target_idx, e.relation()) => li.merge(&info),
                    _ => merged.push((e, info)),
                }
            }
            merged.sort_by_key(|(e, _)| (std::cmp::Reverse(e.weight_q15.unsigned_abs()), e.target_idx));
            merged.truncate(u16::MAX as usize);
            let edge_len = merged.len() as u16;
            let edge_start = u32::try_from(flat_edges.len())
                .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "edge count exceeds u32"))?;
            for (e, info) in merged {
                flat_edges.push(e);
                flat_info.push(info);
            }
            metas.push(NodeMeta {
                concept_id: self.concept_ids[idx],
                edge_start,
                edge_len,
                flags: ReadOnlyBase as u16,
                base_potential: 0.10,
                base_salience_q16: RESTING_SALIENCE_Q16,
                plasticity_flags: 0,
                tag: 0,
                last_spike_tick: 0,
            });
        }
        self.tables.write(out_hdc_path, &flat_info)?;
        drop(flat_info);
        write_hdc_file_with_flags(
            out_hdc_path, SUPERBLOCK_FLAG_READ_ONLY_BASE, &self.vectors, &metas, &flat_edges,
        )?;

        let lang_path = PathBuf::from(format!("{}.lang", out_hdc_path.display()));
        let mut out = BufWriter::new(File::create(lang_path)?);
        writeln!(out, "lang = \"{lang}\"")?;
        // Identity bindings keep exact ConceptNet words from being fuzzy-remapped onto other packs.
        for word in self.words.iter().filter(|w| !w.contains(['"', '\\'])) {
            writeln!(out, "bind \"{word}\" -> \"{word}\"")?;
        }
        for (cid, (text, _)) in self.concept_ids.iter().zip(&self.realizations) {
            let clean: String = text.chars().map(|c| match c { '"' => '\'', c if c.is_control() => ' ', c => c }).collect();
            writeln!(out, "realize {cid} [text] => \"[ConceptNet] {clean}\"")?;
        }
        out.flush()?;

        // `<out>.names`: `concept_id<TAB>phrase`, the exact name of every node, for string
        // lookups (phrase vectors are a similarity code and can coincide for different names).
        let names_path = PathBuf::from(format!("{}.names", out_hdc_path.display()));
        let mut out = BufWriter::new(File::create(names_path)?);
        for (cid, name) in self.concept_ids.iter().zip(&self.names) {
            let clean: String = name.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
            writeln!(out, "{cid}\t{clean}")?;
        }
        out.flush()?;

        let inhibitory = flat_edges.iter().filter(|e| e.weight_q15 < 0).count();
        Ok((self.vectors.len(), flat_edges.len(), inhibitory))
    }
}
