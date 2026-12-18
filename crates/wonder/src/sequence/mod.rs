//! Phase 3: sequence prediction with neuron transition memory.
//!
//! Each paragraph's strongest concepts are routed to a few "neurons" (small bundles that hold
//! the transitions of a group of similar concepts, see [`neurons`]); a prediction is the
//! current paragraph's concepts plus the neurons' predicted transitions ([`carry`]), with the
//! mixing weight chosen on a dev split of the training books. Per-concept transition counts
//! ([`transition`]) with the same carryover are trained alongside as the comparison arm.
//!
//! Only HDC operations and counts; no text, no weights, no gradients.

pub mod carry;
pub mod errors;
pub mod evaluate;
pub mod neurons;
pub mod reservoir;
pub mod score;
pub mod train;
pub mod transition;

use std::io;
use std::path::{Path, PathBuf};

use crate::encode::memory::{ConceptMemory, DEFAULT_FUZZY_THRESHOLD, VectorKind};

/// Opens the concept images, with their `<stem>.indexed.hdc` companions when all exist
/// (neurons route by those similarity-preserving vectors; otherwise by atomic vectors).
pub fn open_concepts(images: &[PathBuf]) -> io::Result<ConceptMemory> {
    let refs: Vec<&Path> = images.iter().map(PathBuf::as_path).collect();
    let mut memory = ConceptMemory::open(&refs, DEFAULT_FUZZY_THRESHOLD)?;
    let indexed: Vec<PathBuf> = images.iter().map(|p| p.with_extension("indexed.hdc")).collect();
    if indexed.iter().all(|p| p.exists()) {
        let refs: Vec<&Path> = indexed.iter().map(PathBuf::as_path).collect();
        memory.attach_indexed(&refs)?;
    }
    Ok(memory)
}

/// The routing vector kind the concept memory supports.
pub fn routing_kind(memory: &ConceptMemory) -> VectorKind {
    if memory.has_indexed() { VectorKind::Indexed } else { VectorKind::Atomic }
}

/// Peak resident memory of this process so far, in MB (0 where `/proc` is not available).
pub fn peak_rss_mb() -> f64 {
    std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|s| {
            s.lines()
                .find_map(|l| l.strip_prefix("VmHWM:"))
                .and_then(|v| v.trim().trim_end_matches("kB").trim().parse::<f64>().ok())
        })
        .map_or(0.0, |kb| kb / 1024.0)
}

/// Fails when training has gone over `budget_mb` of resident memory.
pub fn check_memory(budget_mb: f64) -> io::Result<f64> {
    let peak = peak_rss_mb();
    if peak > budget_mb {
        return Err(io::Error::other(format!(
            "memory budget exceeded: training peak {peak:.0} MB is over the {budget_mb:.0} MB limit"
        )));
    }
    Ok(peak)
}
