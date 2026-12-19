//! Read-only concept memory over one or more Cold `.hdc` images (for example `base.hdc`
//! and `conceptnet.hdc`), matched with codec-lang's fuzzy n-gram phrase encoder.
//!
//! Images are memory-mapped and never written. Two small sorted lookup tables (16 bytes
//! per node): one keyed by concept id, built at open from the node table only, and one keyed
//! by a vector fingerprint for exact phrase hits, built on first use only for images without a
//! `.names` sidecar (building it reads every vector, so the whole image would become resident).
//! Vectors themselves stay in the mapping.
//! Fuzzy matching uses the images' `.lang` sidecar vocabulary (see `vocab.rs`).

use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use codec_lang::encode_phrase_with_ngrams;
use hdc_math::HyperVector10k;
use storage_mmap::HdcMmap;

use super::vocab::FuzzyVocab;

/// Trigram similarity a fuzzy word match must reach (plus same first letter and no added or
/// dropped negating prefix, see `vocab::fuzzy_compatible`).
pub const DEFAULT_FUZZY_THRESHOLD: f32 = 0.85;
/// The Phase 2 matcher's threshold, kept for before/after comparisons.
pub const LEGACY_FUZZY_THRESHOLD: f32 = 0.70;
/// Fuzzy results are cached per word; the cache is cleared when it reaches this size so
/// memory stays flat however many books are read.
const FUZZY_CACHE_CAP: usize = 100_000;

fn fingerprint(v: &HyperVector10k) -> u64 {
    v.0[0] ^ v.0[1].rotate_left(21) ^ v.0[HyperVector10k::WORDS - 1].rotate_left(42)
}

#[derive(Clone, Copy)]
struct Slot {
    key: u64,
    image: u32,
    idx: u32,
}

/// Which vector to use for a concept.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VectorKind {
    /// The compiled phrase vector: a random ID, similar only to identical phrases.
    Atomic,
    /// The random-indexing vector from `<image>.indexed.hdc`: similar for related concepts.
    Indexed,
}

pub struct ConceptMemory {
    images: Vec<HdcMmap>,
    indexed: Vec<HdcMmap>,
    /// Built on the first vector-equality lookup (never when exact matching goes by name).
    by_fingerprint: OnceLock<Vec<Slot>>,
    by_id: Vec<Slot>,
    fuzzy_threshold: f32,
    fuzzy_cache: HashMap<String, Option<u64>>,
    vocab: FuzzyVocab,
    /// Exact concept names from `<image>.names` (phrase → id); empty for images without one.
    names: HashMap<String, u64>,
    id_names: HashMap<u64, String>,
    /// The Phase 2 matcher: exact match by phrase vector, unconstrained fuzzy matching.
    legacy: bool,
}

impl ConceptMemory {
    /// Maps each image read-only, builds the lookup tables and loads each image's
    /// `<image>.lang` sidecar (when present) as the fuzzy-match vocabulary.
    /// Also loads `<image>.names` when present: exact matching then goes by name, and the
    /// fuzzy vocabulary is the single-word concept names.
    pub fn open(paths: &[&Path], fuzzy_threshold: f32) -> io::Result<Self> {
        Self::open_with(paths, fuzzy_threshold, false)
    }

    /// The Phase 2 matcher (vector-equality exact match, `.lang` vocabulary, no fuzzy
    /// constraints), for before/after comparisons only.
    pub fn open_legacy(paths: &[&Path]) -> io::Result<Self> {
        Self::open_with(paths, LEGACY_FUZZY_THRESHOLD, true)
    }

    fn open_with(paths: &[&Path], fuzzy_threshold: f32, legacy: bool) -> io::Result<Self> {
        let images = paths.iter().map(|p| HdcMmap::open(p)).collect::<io::Result<Vec<_>>>()?;
        let (mut names, mut id_names) = (HashMap::new(), HashMap::new());
        for p in paths {
            let path = PathBuf::from(format!("{}.names", p.display()));
            if !path.exists() {
                continue;
            }
            for line in std::fs::read_to_string(path)?.lines() {
                // `id<TAB>name`, optionally `<TAB>label` (Wikidata images).
                let mut cols = line.split('\t');
                let (Some(id), Some(name)) = (cols.next(), cols.next()) else { continue };
                let Ok(id) = id.parse::<u64>() else { continue };
                names.entry(name.to_string()).or_insert(id);
                id_names.entry(id).or_insert_with(|| name.to_string());
            }
        }
        let vocab = if names.is_empty() || legacy {
            let sidecars: Vec<PathBuf> = paths.iter().map(|p| PathBuf::from(format!("{}.lang", p.display()))).collect();
            let sidecar_refs: Vec<&Path> = sidecars.iter().map(PathBuf::as_path).collect();
            FuzzyVocab::from_sidecars(&sidecar_refs)?
        } else {
            let mut v = FuzzyVocab::default();
            let mut single: Vec<&String> = names.keys().filter(|n| !n.contains(' ')).collect();
            single.sort();
            for n in single {
                v.insert(n.clone(), n.clone());
            }
            v
        };
        let mut m = Self::from_images(images, vocab, fuzzy_threshold);
        (m.names, m.id_names, m.legacy) = (names, id_names, legacy);
        Ok(m)
    }

    /// Number of graph edges the concept has (0 if unknown): how established it is.
    pub fn degree(&self, concept_id: u64) -> u16 {
        self.locate(concept_id).map_or(0, |(mmap, idx, _)| mmap.metas()[idx].edge_len)
    }

    /// The concept's exact name, when its image has a `.names` sidecar.
    pub fn name_of(&self, concept_id: u64) -> Option<&str> {
        self.id_names.get(&concept_id).map(String::as_str)
    }

    pub fn from_images(images: Vec<HdcMmap>, vocab: FuzzyVocab, fuzzy_threshold: f32) -> Self {
        let mut by_id = Vec::new();
        for (image, mmap) in images.iter().enumerate() {
            for (idx, meta) in mmap.metas().iter().enumerate() {
                by_id.push(Slot { key: meta.concept_id, image: image as u32, idx: idx as u32 });
            }
        }
        by_id.sort_unstable_by_key(|s| s.key);
        // The first image listed wins when two images carry the same concept id.
        by_id.dedup_by_key(|s| s.key);
        Self {
            images, indexed: Vec::new(), by_fingerprint: OnceLock::new(), by_id, fuzzy_threshold, fuzzy_cache: HashMap::new(), vocab,
            names: HashMap::new(), id_names: HashMap::new(), legacy: false,
        }
    }

    pub fn len(&self) -> usize {
        self.by_id.len()
    }

    pub fn is_empty(&self) -> bool {
        self.by_id.is_empty()
    }

    fn vector_at(&self, slot: Slot) -> &HyperVector10k {
        &self.images[slot.image as usize].vectors()[slot.idx as usize]
    }

    /// The concept's atomic image, its index there and the image's position in `open`'s list.
    pub fn locate(&self, concept_id: u64) -> Option<(&HdcMmap, usize, usize)> {
        let pos = self.by_id.binary_search_by_key(&concept_id, |s| s.key).ok()?;
        let slot = self.by_id[pos];
        Some((&self.images[slot.image as usize], slot.idx as usize, slot.image as usize))
    }

    fn concept_id_at(&self, slot: Slot) -> u64 {
        self.images[slot.image as usize].metas()[slot.idx as usize].concept_id
    }

    /// Attaches one indexed companion image per atomic image, in the same order. Each must
    /// have the same nodes in the same order (it is built from the atomic image).
    pub fn attach_indexed(&mut self, paths: &[&Path]) -> io::Result<()> {
        if paths.len() != self.images.len() {
            return Err(io::Error::other("need exactly one indexed image per concept image"));
        }
        let mut indexed = Vec::with_capacity(paths.len());
        for (atomic, path) in self.images.iter().zip(paths) {
            let mmap = HdcMmap::open(path)?;
            let same = mmap.metas().len() == atomic.metas().len()
                && mmap.metas().iter().zip(atomic.metas()).all(|(a, b)| a.concept_id == b.concept_id);
            if !same {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!("{} does not match its concept image; rebuild it with peeso-cli index-concepts", path.display()),
                ));
            }
            indexed.push(mmap);
        }
        self.indexed = indexed;
        Ok(())
    }

    pub fn has_indexed(&self) -> bool {
        !self.indexed.is_empty()
    }

    /// The stored atomic hypervector of a concept.
    pub fn vector(&self, concept_id: u64) -> Option<&HyperVector10k> {
        self.vector_of(concept_id, VectorKind::Atomic)
    }

    /// A concept's vector of the given kind (`None` for `Indexed` without indexed images).
    pub fn vector_of(&self, concept_id: u64, kind: VectorKind) -> Option<&HyperVector10k> {
        let pos = self.by_id.binary_search_by_key(&concept_id, |s| s.key).ok()?;
        let slot = self.by_id[pos];
        match kind {
            VectorKind::Atomic => Some(self.vector_at(slot)),
            VectorKind::Indexed => self.indexed.get(slot.image as usize).map(|m| &m.vectors()[slot.idx as usize]),
        }
    }

    /// Up to `k` strongest excitatory neighbours of a concept in its Cold graph, as
    /// `(concept_id, weight)` (the graph's own synapses, e.g. ConceptNet relations).
    pub fn neighbours(&self, concept_id: u64, k: usize) -> Vec<(u64, f32)> {
        let Ok(pos) = self.by_id.binary_search_by_key(&concept_id, |s| s.key) else { return Vec::new() };
        let slot = self.by_id[pos];
        let mmap = &self.images[slot.image as usize];
        let mut out: Vec<(u64, f32)> = mmap
            .edges_for_node(slot.idx as usize)
            .iter()
            .filter(|e| e.weight_q15 > 0)
            .filter_map(|e| mmap.metas().get(e.target_idx as usize).map(|m| (m.concept_id, f32::from(e.weight_q15) / 32_767.0)))
            .collect();
        out.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
        out.truncate(k);
        out
    }

    /// All concept ids, ascending (used by the random-concept baseline).
    pub fn concept_ids(&self) -> impl Iterator<Item = u64> + '_ {
        self.by_id.iter().map(|s| s.key)
    }

    /// The concept named exactly `phrase` (lowercase, words joined by single spaces). Images
    /// without a `.names` sidecar (and legacy mode) fall back to vector equality, which can
    /// confuse names whose phrase vectors coincide ("men", "x men", "men's").
    pub fn exact(&self, phrase: &str) -> Option<u64> {
        if !self.legacy && !self.names.is_empty() {
            return self.names.get(phrase).copied();
        }
        let hv = encode_phrase_with_ngrams(phrase);
        let key = fingerprint(&hv);
        let table = self.fingerprints();
        let start = table.partition_point(|s| s.key < key);
        table[start..]
            .iter()
            .take_while(|s| s.key == key)
            .find(|s| self.vector_at(**s) == &hv)
            .map(|s| self.concept_id_at(*s))
    }

    fn fingerprints(&self) -> &[Slot] {
        self.by_fingerprint.get_or_init(|| {
            let mut t = Vec::new();
            for (image, mmap) in self.images.iter().enumerate() {
                for (idx, vec) in mmap.vectors().iter().enumerate() {
                    t.push(Slot { key: fingerprint(vec), image: image as u32, idx: idx as u32 });
                }
            }
            t.sort_unstable_by_key(|s| s.key);
            t
        })
    }

    /// Concept for a word that has no exact match: codec-lang's n-gram matcher finds the
    /// closest vocabulary word (from the images' `.lang` sidecars), which must itself be a
    /// concept. Results are cached.
    pub fn fuzzy(&mut self, word: &str) -> Option<u64> {
        if let Some(hit) = self.fuzzy_cache.get(word) {
            return *hit;
        }
        let hit = self.fuzzy_detail(word).and_then(|(w, _)| self.exact(&w));
        if self.fuzzy_cache.len() >= FUZZY_CACHE_CAP {
            self.fuzzy_cache.clear();
        }
        self.fuzzy_cache.insert(word.to_string(), hit);
        hit
    }

    /// Diagnostic form of `fuzzy`: the vocabulary word it would pick and its trigram
    /// similarity (the fuzzy confidence). Not cached.
    pub fn fuzzy_detail(&self, word: &str) -> Option<(String, f32)> {
        self.vocab.best_match_scored(word, self.fuzzy_threshold, !self.legacy).map(|(w, sim)| (w.to_string(), sim))
    }
}
