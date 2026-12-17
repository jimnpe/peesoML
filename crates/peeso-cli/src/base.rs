use std::io;
use std::path::Path;

use codec_lang::seed::SeedGraphSpec;
use storage_mmap::{NodeMeta, RESTING_SALIENCE_Q16, ReadOnlyBase, SynapseEdge, write_hdc_file};

/// Compiles `seed_path` (TOML seed triples) into an immutable `base.hdc` image on disk.
/// Sets `flags = ReadOnlyBase`, `base_salience_q16` to resting floor (0.10), and `plasticity_flags = 0`.
pub fn compile_base(seed_path: &Path, out_hdc_path: &Path) -> io::Result<usize> {
    let spec = SeedGraphSpec::from_file(seed_path)?;
    let triple_count = spec.triples.len();
    let mut vectors = Vec::with_capacity(triple_count * 2);
    let mut metas = Vec::with_capacity(triple_count * 2);
    let mut edges = Vec::with_capacity(triple_count);

    for triple in &spec.triples {
        let cause_idx = vectors.len();
        let effect_idx = cause_idx + 1;
        let edge_idx = edges.len();
        vectors.push(spec.cause_vector(triple));
        vectors.push(spec.effect_vector(triple));

        metas.push(NodeMeta {
            concept_id: triple.id * 10, edge_start: edge_idx as u32, edge_len: 1,
            flags: ReadOnlyBase as u16, base_potential: 0.10, base_salience_q16: RESTING_SALIENCE_Q16,
            plasticity_flags: 0, tag: triple.layer, last_spike_tick: 0,
        });
        metas.push(NodeMeta {
            concept_id: triple.id * 10 + 1, edge_start: 0, edge_len: 0,
            flags: ReadOnlyBase as u16, base_potential: 0.10, base_salience_q16: RESTING_SALIENCE_Q16,
            plasticity_flags: 0, tag: triple.layer, last_spike_tick: 0,
        });
        edges.push(SynapseEdge {
            target_idx: effect_idx as u32, weight_q15: 16_384, delay_ticks: 1, plasticity_flags: 0,
        });
    }

    write_hdc_file(out_hdc_path, &vectors, &metas, &edges)?;
    Ok(triple_count)
}
