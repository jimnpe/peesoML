//! Phase 3: sequence prediction. A paragraph's context is the bundle of the last N paragraph
//! vectors, each permuted by its position (`permute^1` for the most recent). One associative
//! memory holds `bind(context, next)` for every pair read, as weighted-majority vote totals;
//! its thresholded vector is the overlay `wonder.hdc`. Predicting is unbinding: `memory ⊗
//! context` is a noisy copy of the next paragraph's vector, cleaned up against concept memory.
//!
//! Only HDC operations; no text, no weights, no gradients.

pub mod errors;
pub mod evaluate;
pub mod reservoir;
pub mod score;
pub mod train;
pub mod transition;

use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use hdc_math::{HyperVector10k, WeightedBundle};
use storage_mmap::{NodeMeta, RESTING_SALIENCE_Q16, write_hdc_file_with_flags};

/// `concept_id` of the single node in `wonder.hdc` that holds the sequence memory.
pub const SEQUENCE_NODE_ID: u64 = 0x574F_4E44_4552_5351; // "WONDERSQ"
const COUNTERS_MAGIC: &[u8; 8] = b"WONDSEQ1";

/// Context of the paragraphs in `recent` (oldest first, most recent last).
pub fn context_vector(recent: &[HyperVector10k]) -> Option<HyperVector10k> {
    let permuted: Vec<HyperVector10k> = recent.iter().rev().enumerate().map(|(k, v)| v.permute(k + 1)).collect();
    (!permuted.is_empty()).then(|| HyperVector10k::bundle(&permuted))
}

/// The associative sequence memory: vote totals of every `bind(context, next)` read so far.
pub struct SequenceMemory {
    votes: Box<WeightedBundle>,
    pub context_len: u32,
    pub pairs: u64,
}

impl SequenceMemory {
    pub fn new(context_len: u32) -> Self {
        Self { votes: Box::new(WeightedBundle::new()), context_len, pairs: 0 }
    }

    pub fn learn(&mut self, context: &HyperVector10k, next: &HyperVector10k) {
        self.votes.add(&context.bind(next), 1);
        self.pairs += 1;
    }

    /// The thresholded memory vector (what `wonder.hdc` stores).
    pub fn vector(&self) -> HyperVector10k {
        self.votes.finish()
    }

    /// Noisy estimate of the next paragraph's vector, from a memory vector and a context.
    pub fn predict(memory_vector: &HyperVector10k, context: &HyperVector10k) -> HyperVector10k {
        memory_vector.bind(context)
    }

    /// `<overlay>.counters`: the vote totals, so learning can resume exactly.
    pub fn counters_path(overlay: &Path) -> PathBuf {
        PathBuf::from(format!("{}.counters", overlay.display()))
    }

    /// Writes `overlay` (one node: the memory vector) and its counters, each through a
    /// temporary file and a rename, so a crash leaves the previous checkpoint intact.
    pub fn save(&self, overlay: &Path) -> io::Result<()> {
        let meta = NodeMeta {
            concept_id: SEQUENCE_NODE_ID,
            edge_start: 0,
            edge_len: 0,
            flags: 0,
            base_potential: 0.0,
            base_salience_q16: RESTING_SALIENCE_Q16,
            plasticity_flags: 0,
            tag: 0,
            last_spike_tick: 0,
        };
        let tmp = PathBuf::from(format!("{}.tmp", overlay.display()));
        write_hdc_file_with_flags(&tmp, 0, &[self.vector()], &[meta], &[])?;
        fs::rename(&tmp, overlay)?;

        let counters = Self::counters_path(overlay);
        let tmp = PathBuf::from(format!("{}.tmp", counters.display()));
        let mut out = Vec::with_capacity(32 + HyperVector10k::BITS * 4);
        out.extend_from_slice(COUNTERS_MAGIC);
        out.extend_from_slice(&self.context_len.to_le_bytes());
        out.extend_from_slice(&self.votes.operands().to_le_bytes());
        out.extend_from_slice(&self.pairs.to_le_bytes());
        for v in self.votes.sums() {
            out.extend_from_slice(&v.to_le_bytes());
        }
        let mut f = fs::File::create(&tmp)?;
        f.write_all(&out)?;
        f.sync_all()?;
        fs::rename(&tmp, counters)
    }

    /// Restores from `overlay`'s counters file.
    pub fn load(overlay: &Path) -> io::Result<Self> {
        let mut bytes = Vec::new();
        fs::File::open(Self::counters_path(overlay))?.read_to_end(&mut bytes)?;
        let bad = || io::Error::new(io::ErrorKind::InvalidData, "not a wonder sequence counters file");
        if bytes.len() != 24 + HyperVector10k::BITS * 4 || &bytes[..8] != COUNTERS_MAGIC {
            return Err(bad());
        }
        let u32_at = |i: usize| u32::from_le_bytes(bytes[i..i + 4].try_into().expect("4 bytes"));
        let context_len = u32_at(8);
        let operands = u32_at(12);
        let pairs = u64::from_le_bytes(bytes[16..24].try_into().expect("8 bytes"));
        let mut sums = Box::new([0i32; HyperVector10k::BITS]);
        for (i, slot) in sums.iter_mut().enumerate() {
            *slot = i32::from_le_bytes(bytes[24 + i * 4..28 + i * 4].try_into().expect("4 bytes"));
        }
        Ok(Self { votes: Box::new(WeightedBundle::from_sums(&sums, operands)), context_len, pairs })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unbinding_recovers_a_stored_successor() {
        let a = HyperVector10k::from_seed(1);
        let b = HyperVector10k::from_seed(2);
        let c = HyperVector10k::from_seed(3);
        let mut m = SequenceMemory::new(3);
        let ctx = |v: HyperVector10k| context_vector(&[v]).unwrap();
        m.learn(&ctx(a), &b);
        m.learn(&ctx(b), &c);
        m.learn(&ctx(c), &a);
        let mv = m.vector();
        // Each of three superposed pairs comes back with ~75% of its bits.
        assert!(SequenceMemory::predict(&mv, &ctx(a)).similarity(&b) > 0.7);
        assert!(SequenceMemory::predict(&mv, &ctx(b)).similarity(&c) > 0.7);
        assert!(SequenceMemory::predict(&mv, &ctx(a)).similarity(&c) < 0.55);
    }

    #[test]
    fn position_matters_in_the_context() {
        let (a, b, c) = (HyperVector10k::from_seed(1), HyperVector10k::from_seed(2), HyperVector10k::from_seed(3));
        let abc = context_vector(&[a, b, c]).unwrap();
        // Same paragraphs, different order: no shared (paragraph, position) pair.
        assert!(abc.similarity(&context_vector(&[b, c, a]).unwrap()) < 0.55);
        // Same most recent paragraph: they share part of the context.
        assert!(abc.similarity(&context_vector(&[b, a, c]).unwrap()) > 0.6);
    }

    #[test]
    fn save_and_load_round_trip() {
        let dir = std::env::temp_dir().join(format!("wonder_seq_{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("wonder.hdc");
        let mut m = SequenceMemory::new(3);
        m.learn(&HyperVector10k::from_seed(5), &HyperVector10k::from_seed(6));
        m.save(&path).unwrap();
        let back = SequenceMemory::load(&path).unwrap();
        assert_eq!((back.pairs, back.context_len), (1, 3));
        assert_eq!(back.vector(), m.vector());
        assert!(storage_mmap::HdcMmap::open(&path).is_ok());
        fs::remove_dir_all(dir).unwrap();
    }
}
