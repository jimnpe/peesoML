//! Cold tier: the consolidated `memories.hdc` image, read zero-copy through `HdcMmap`.
//!
//! Each node is one memory: its hypervector, a `NodeMeta` whose `concept_id` is the memory id,
//! and its learned association synapses as `SynapseEdge`s (weight in Q15, plastic flag set).

use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::Path;

use hdc_math::HyperVector10k;
use storage_mmap::{
    HdcMmap, NodeFlags, NodeMeta, RESTING_SALIENCE_Q16, SUPERBLOCK_FLAG_PERSONAL_OVERLAY,
    SynapseEdge, write_hdc_file_with_flags,
};

use crate::journal::tmp_path;

/// Most association synapses kept per memory when consolidating.
pub const MAX_EDGES_PER_MEMORY: usize = 32;
/// Synapses weaker than this are dropped when consolidating.
pub const MIN_EDGE_WEIGHT: f32 = 0.05;

#[allow(clippy::len_without_is_empty)]
pub struct ColdImage {
    pub mmap: HdcMmap,
    /// memory id -> node index. Only ids, never the vectors, are kept off-disk.
    pub index: HashMap<u64, usize>,
}

impl ColdImage {
    pub fn open(path: &Path) -> io::Result<Option<Self>> {
        if !path.exists() {
            return Ok(None);
        }
        let mmap = HdcMmap::open(path)?;
        let index = mmap
            .metas()
            .iter()
            .enumerate()
            .map(|(i, m)| (m.concept_id, i))
            .collect();
        Ok(Some(Self { mmap, index }))
    }

    pub fn vector(&self, id: u64) -> Option<&HyperVector10k> {
        self.index.get(&id).map(|&i| &self.mmap.vectors()[i])
    }

    pub fn len(&self) -> usize {
        self.index.len()
    }

    /// Outgoing association synapses of memory `id` as `(target id, weight)`.
    pub fn edges_of(&self, id: u64) -> Vec<(u64, f32)> {
        let Some(&idx) = self.index.get(&id) else {
            return Vec::new();
        };
        let metas = self.mmap.metas();
        self.mmap
            .edges_for_node(idx)
            .iter()
            .filter_map(|e| {
                let target = metas.get(e.target_idx as usize)?.concept_id;
                Some((target, q15_to_weight(e.weight_q15)))
            })
            .collect()
    }
}

/// One memory to write into a new Cold image.
pub struct ColdNode {
    pub id: u64,
    pub vector: HyperVector10k,
    pub created_unix: u64,
    pub edges: Vec<(u64, f32)>,
}

/// Writes `nodes` as a fresh image at `path` (via a temp file + rename, so a crash mid-write
/// leaves the old image intact). Edges to ids not in `nodes` are dropped.
pub fn write_image(path: &Path, nodes: &[ColdNode]) -> io::Result<()> {
    let new_idx: HashMap<u64, u32> =
        nodes.iter().enumerate().map(|(i, n)| (n.id, i as u32)).collect();
    let mut vectors = Vec::with_capacity(nodes.len());
    let mut metas = Vec::with_capacity(nodes.len());
    let mut edges = Vec::new();
    for node in nodes {
        let mut kept: Vec<(u32, f32)> = node
            .edges
            .iter()
            .filter(|(_, w)| w.abs() >= MIN_EDGE_WEIGHT)
            .filter_map(|(t, w)| new_idx.get(t).map(|&i| (i, *w)))
            .collect();
        kept.sort_by(|a, b| b.1.abs().total_cmp(&a.1.abs()));
        kept.truncate(MAX_EDGES_PER_MEMORY);
        let edge_start = edges.len() as u32;
        for (target_idx, w) in &kept {
            edges.push(SynapseEdge {
                target_idx: *target_idx,
                weight_q15: weight_to_q15(*w),
                delay_ticks: 1,
                plasticity_flags: 1,
            });
        }
        vectors.push(node.vector);
        metas.push(NodeMeta {
            concept_id: node.id,
            edge_start,
            edge_len: kept.len() as u16,
            flags: NodeFlags::PlasticPersonal as u16,
            base_potential: 0.0,
            base_salience_q16: RESTING_SALIENCE_Q16,
            plasticity_flags: 1,
            tag: 0,
            last_spike_tick: node.created_unix,
        });
    }
    let tmp = tmp_path(path);
    write_hdc_file_with_flags(&tmp, SUPERBLOCK_FLAG_PERSONAL_OVERLAY, &vectors, &metas, &edges)?;
    fs::rename(tmp, path)
}

/// Synapse weights live in `-1.0..=2.0`; Q15 here means `weight * 16_384`, saturating.
fn weight_to_q15(w: f32) -> i16 {
    (w * 16_384.0).round().clamp(f32::from(i16::MIN), f32::from(i16::MAX)) as i16
}

fn q15_to_weight(q: i16) -> f32 {
    f32::from(q) / 16_384.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn image_round_trips_vectors_and_edges() {
        let dir = std::env::temp_dir().join(format!("peeso-cold-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("m.hdc");
        let a = HyperVector10k::from_label("a");
        let b = HyperVector10k::from_label("b");
        let nodes = vec![
            ColdNode { id: 10, vector: a, created_unix: 1, edges: vec![(20, 0.75), (99, 1.0)] },
            ColdNode { id: 20, vector: b, created_unix: 2, edges: vec![(10, 0.01)] },
        ];
        write_image(&path, &nodes).unwrap();
        let img = ColdImage::open(&path).unwrap().unwrap();
        assert_eq!(img.len(), 2);
        assert_eq!(img.vector(20), Some(&b));
        assert_eq!(img.edges_of(10), vec![(20, 0.75)]); // edge to unknown id 99 dropped
        assert!(img.edges_of(20).is_empty()); // too weak, dropped
        fs::remove_dir_all(dir).unwrap();
    }
}
