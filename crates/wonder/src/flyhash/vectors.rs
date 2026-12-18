//! Part B: FlyHash codes of dense hypervectors (concept vectors, paragraph bundles) and an
//! inverted index on active units, as a nearest-neighbour shortlist that is then re-ranked by
//! exact Hamming similarity.

use std::io;
use std::path::Path;

use hdc_math::HyperVector10k;

use super::config::FlyConfig;
use super::index::FlyIndex;
use super::Projection;

/// Input bits of a hypervector.
pub const BITS: usize = HyperVector10k::WORDS * 64;

pub struct FlyVectors {
    pub proj: Projection,
    pub index: FlyIndex,
    pub shortlist: usize,
}

/// Bytes the index would take for `n` items (postings plus offsets), before building it.
pub fn index_bytes(cfg: &FlyConfig, n: usize) -> usize {
    let outputs = cfg.outputs(BITS);
    4 * (n * cfg.active(outputs) + outputs + 1)
}

impl FlyVectors {
    pub fn build(proj: Projection, vectors: &[&HyperVector10k], shortlist: usize) -> Self {
        let index = FlyIndex::build(proj.outputs(), vectors.len(), |i| proj.code_bits(vectors[i]));
        Self { proj, index, shortlist }
    }

    /// Uses the stored projection in `dir` (or creates and stores it) and stores the index as
    /// `<name>.flyidx`.
    pub fn build_stored(cfg: FlyConfig, vectors: &[&HyperVector10k], shortlist: usize, dir: &Path, name: &str) -> io::Result<Self> {
        let proj = Projection::load_or_create(&dir.join("vectors.flyproj"), cfg, BITS)?;
        let fly = Self::build(proj, vectors, shortlist);
        fly.index.save(&dir.join(format!("{name}.flyidx")))?;
        Ok(fly)
    }

    /// The `k` items most similar to `query` among the shortlist, by exact matching bits
    /// (ties: lower item first), as `(item, matching bits)`.
    pub fn nearest<'v>(&self, query: &HyperVector10k, vector: impl Fn(u32) -> &'v HyperVector10k, k: usize) -> Vec<(u32, u32)> {
        let code = self.proj.code_bits(query);
        let mut out: Vec<(u32, u32)> = self
            .index
            .candidates(&code, self.shortlist.max(k))
            .into_iter()
            .map(|(i, _)| (i, query.matching_bits(vector(i))))
            .collect();
        out.sort_unstable_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        out.truncate(k);
        out
    }
}

/// Brute force: the `k` items most similar to `query` (ties: lower item first).
pub fn brute_nearest(query: &HyperVector10k, vectors: &[&HyperVector10k], k: usize) -> Vec<(u32, u32)> {
    let mut best: Vec<(u32, u32)> = Vec::with_capacity(k + 1);
    for (i, v) in vectors.iter().enumerate() {
        let s = query.matching_bits(v);
        if best.len() < k || best.last().is_some_and(|&(_, bs)| s > bs) {
            let pos = best.partition_point(|&(_, bs)| bs >= s);
            best.insert(pos, (i as u32, s));
            best.truncate(k);
        }
    }
    best
}
