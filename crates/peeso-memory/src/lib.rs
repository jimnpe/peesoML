//! `peeso-memory`: permanent memory for LLM apps, built on peesoML's three tiers.
//!
//! - **Hot**: `snn_kernel::HotRingBuffer`, 64 memories (80 KiB of vectors) pinned with `mlock`.
//!   Searched first, in microseconds.
//! - **Warm**: memories in RAM with leaky integrate-and-fire potentials, plus the plastic
//!   association synapses learned when memories are recalled together. Brand-new memories
//!   stay here until they are consolidated.
//! - **Cold**: `memories.hdc`, a 4 KiB-aligned image read zero-copy via `mmap`.
//!
//! The words of each memory live in `memories.jsonl` next to the image. No language model runs
//! here: an LLM is only a client that calls `remember` / `recall` over MCP.

mod cold;
mod journal;
pub mod mcp;
mod recall;
pub mod text;

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use hdc_math::HyperVector10k;
use snn_kernel::HotRingBuffer;

use cold::{ColdImage, ColdNode};
use journal::{Journal, MemoryText};
pub use recall::{Hit, RecallReport, Tier};

/// Fresh (unconsolidated) memories that trigger an automatic consolidation into Cold.
pub const AUTO_CONSOLIDATE_AT: usize = 256;
/// A new memory this similar to an existing one is treated as the same memory.
pub const DUPLICATE_SIMILARITY: f32 = 0.95;

#[derive(Clone, Debug)]
pub(crate) struct WarmMemory {
    pub vector: HyperVector10k,
    pub potential: f32,
    /// Tick of the last firing caused directly by remember/recall (not by a synapse).
    pub last_driven_tick: u64,
    /// Not yet written to the Cold image.
    pub fresh: bool,
}

pub struct MemoryStore {
    dir: PathBuf,
    journal: Journal,
    texts: BTreeMap<u64, MemoryText>,
    cold: Option<ColdImage>,
    warm: HashMap<u64, WarmMemory>,
    synapses: HashMap<(u64, u64), f32>,
    hot: Box<HotRingBuffer>,
    tick: u64,
    next_id: u64,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Remembered {
    New(u64),
    AlreadyKnown(u64),
}

#[derive(Debug)]
pub struct Stats {
    pub memories: usize,
    pub hot: usize,
    pub hot_pinned: bool,
    pub warm: usize,
    pub warm_unconsolidated: usize,
    pub cold: usize,
    pub cold_bytes: u64,
    pub synapses: usize,
    pub dir: PathBuf,
}

impl MemoryStore {
    /// Opens (or creates) a memory store in `dir`.
    pub fn open(dir: &Path) -> io::Result<Self> {
        fs::create_dir_all(dir)?;
        let journal = Journal::new(dir.join("memories.jsonl"));
        let texts = journal.load()?;
        let cold = ColdImage::open(&dir.join("memories.hdc"))?;
        let next_id = texts.keys().max().map_or(1, |m| m + 1);
        let mut hot = Box::new(HotRingBuffer::new());
        hot.pin_memory(); // re-pin: the ring moved into the Box after `new()` pinned it
        let mut store = Self {
            dir: dir.to_path_buf(),
            journal,
            texts,
            cold,
            warm: HashMap::new(),
            synapses: HashMap::new(),
            hot,
            tick: 0,
            next_id,
        };
        // Memories written since the last consolidation are not in the image yet: keep them Warm.
        let fresh: Vec<(u64, String)> = store
            .texts
            .values()
            .filter(|m| store.cold.as_ref().is_none_or(|c| c.vector(m.id).is_none()))
            .map(|m| (m.id, m.text.clone()))
            .collect();
        for (id, text) in fresh {
            let vector = text::encode(&text).unwrap_or_else(HyperVector10k::zero);
            store.warm.insert(id, WarmMemory { vector, potential: 0.0, last_driven_tick: 0, fresh: true });
        }
        store.restore_hot();
        Ok(store)
    }

    /// Default location: `$PEESO_MEMORY_DIR`, else `~/.peeso-memory`.
    pub fn default_dir() -> PathBuf {
        if let Some(d) = std::env::var_os("PEESO_MEMORY_DIR") {
            return PathBuf::from(d);
        }
        let home = std::env::var_os("HOME").map_or_else(|| PathBuf::from("."), PathBuf::from);
        home.join(".peeso-memory")
    }

    /// Stores a fact. It enters Warm and fires straight into Hot (just-learned = in mind).
    pub fn remember(&mut self, fact: &str) -> io::Result<Remembered> {
        let fact = fact.trim();
        self.decay_tick();
        let Some(vector) = text::encode(fact) else {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "no content words to remember"));
        };
        if let Some(id) = self.find_duplicate(&vector, fact) {
            self.inject(id, 1.0);
            self.fire_ready(&[id]);
            return Ok(Remembered::AlreadyKnown(id));
        }
        let id = self.next_id;
        self.next_id += 1;
        let m = MemoryText { id, created_unix: now_unix(), text: fact.to_string() };
        self.journal.append_add(&m)?;
        self.texts.insert(id, m);
        self.warm.insert(id, WarmMemory { vector, potential: 0.0, last_driven_tick: 0, fresh: true });
        self.inject(id, 1.0);
        self.fire_ready(&[id]);
        if self.warm.values().filter(|w| w.fresh).count() >= AUTO_CONSOLIDATE_AT {
            self.consolidate()?;
        }
        Ok(Remembered::New(id))
    }

    /// Bulk import: stores facts without the duplicate check or spiking, then consolidates
    /// once. For loading thousands of memories (e.g. the benchmark or a migration).
    pub fn import<'a>(&mut self, facts: impl IntoIterator<Item = &'a str>) -> io::Result<usize> {
        let mut batch = Vec::new();
        for fact in facts {
            let Some(vector) = text::encode(fact) else { continue };
            let id = self.next_id;
            self.next_id += 1;
            batch.push(MemoryText { id, created_unix: now_unix(), text: fact.trim().to_string() });
            self.warm.insert(id, WarmMemory { vector, potential: 0.0, last_driven_tick: 0, fresh: true });
        }
        self.journal.append_adds(&batch)?;
        let n = batch.len();
        self.texts.extend(batch.into_iter().map(|m| (m.id, m)));
        self.consolidate()?;
        Ok(n)
    }

    /// Forgets a memory everywhere. Its text is purged from disk at the next consolidation.
    pub fn forget(&mut self, id: u64) -> io::Result<bool> {
        if self.texts.remove(&id).is_none() {
            return Ok(false);
        }
        self.journal.append_forget(id)?;
        self.warm.remove(&id);
        self.hot.evict_concept(id);
        self.synapses.retain(|(a, b), _| *a != id && *b != id);
        Ok(true)
    }

    pub fn text_of(&self, id: u64) -> Option<&str> {
        self.texts.get(&id).map(|m| m.text.as_str())
    }

    /// Like sleep: writes every live memory and learned synapse into a new Cold image and
    /// compacts the journal. Returns how many memories the image now holds.
    pub fn consolidate(&mut self) -> io::Result<usize> {
        let mut nodes = Vec::with_capacity(self.texts.len());
        for m in self.texts.values() {
            let vector = match (self.warm.get(&m.id), self.cold.as_ref().and_then(|c| c.vector(m.id))) {
                (Some(w), _) => w.vector,
                (None, Some(v)) => *v,
                (None, None) => text::encode(&m.text).unwrap_or_else(HyperVector10k::zero),
            };
            let mut edges: HashMap<u64, f32> =
                self.cold.as_ref().map(|c| c.edges_of(m.id)).unwrap_or_default().into_iter().collect();
            for (&(pre, post), &w) in &self.synapses {
                if pre == m.id {
                    edges.insert(post, w);
                }
            }
            nodes.push(ColdNode { id: m.id, vector, created_unix: m.created_unix, edges: edges.into_iter().collect() });
        }
        let path = self.dir.join("memories.hdc");
        self.cold = None; // unmap before replacing the file
        cold::write_image(&path, &nodes)?;
        self.cold = ColdImage::open(&path)?;
        self.journal.compact(&self.texts)?;
        for w in self.warm.values_mut() {
            w.fresh = false;
        }
        self.save_hot()?;
        Ok(nodes.len())
    }

    pub fn stats(&self) -> Stats {
        Stats {
            memories: self.texts.len(),
            hot: self.hot.active_count(),
            hot_pinned: self.hot.pinned,
            warm: self.warm.len(),
            warm_unconsolidated: self.warm.values().filter(|w| w.fresh).count(),
            cold: self.cold.as_ref().map_or(0, |c| c.len()),
            cold_bytes: fs::metadata(self.dir.join("memories.hdc")).map_or(0, |m| m.len()),
            synapses: self.synapses.len(),
            dir: self.dir.clone(),
        }
    }

    fn find_duplicate(&self, vector: &HyperVector10k, fact: &str) -> Option<u64> {
        let same_text = self.texts.values().find(|m| m.text.eq_ignore_ascii_case(fact));
        if let Some(m) = same_text {
            return Some(m.id);
        }
        self.all_vectors()
            .find(|(_, v)| v.similarity(vector) >= DUPLICATE_SIMILARITY)
            .map(|(id, _)| id)
    }

    /// Every live memory's vector, from Warm or Cold.
    fn all_vectors(&self) -> impl Iterator<Item = (u64, HyperVector10k)> + '_ {
        self.texts.keys().filter_map(|&id| self.vector_of(id).map(|v| (id, v)))
    }

    pub(crate) fn vector_of(&self, id: u64) -> Option<HyperVector10k> {
        self.warm
            .get(&id)
            .map(|w| w.vector)
            .or_else(|| self.cold.as_ref().and_then(|c| c.vector(id).copied()))
    }

    fn save_hot(&self) -> io::Result<()> {
        let ids: Vec<u64> = self.hot.iter_active().map(|(id, _, _)| id).collect();
        fs::write(self.dir.join("hot.json"), serde_json::to_string(&ids)?)
    }

    fn restore_hot(&mut self) {
        let Ok(raw) = fs::read_to_string(self.dir.join("hot.json")) else { return };
        let ids: Vec<u64> = serde_json::from_str(&raw).unwrap_or_default();
        for id in ids {
            if self.texts.contains_key(&id)
                && let Some(v) = self.vector_of(id)
            {
                self.hot.promote(id, v, 0.5, 0);
            }
        }
    }

    /// Saves the Hot working set so the next session starts with it in mind.
    pub fn flush(&self) -> io::Result<()> {
        self.save_hot()
    }
}

impl Drop for MemoryStore {
    fn drop(&mut self) {
        let _ = self.save_hot();
    }
}

pub(crate) fn now_unix() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}
