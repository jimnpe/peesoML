use std::io::{self, Error, ErrorKind};
use std::path::{Path, PathBuf};

use codec_lang::seed::SeedGraphSpec;
use hdc_math::HyperVector10k;
use snn_kernel::SnnKernel;
use storage_mmap::{
    HdcMmap, NodeMeta, RESTING_SALIENCE_Q16, ReadOnlyBase, SUPERBLOCK_FLAG_READ_ONLY_BASE,
    SynapseEdge, write_hdc_file,
};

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
            concept_id: triple.id * 10,
            edge_start: edge_idx as u32,
            edge_len: 1,
            flags: ReadOnlyBase as u16,
            base_potential: 0.10,
            base_salience_q16: RESTING_SALIENCE_Q16,
            plasticity_flags: 0,
            tag: triple.layer,
            last_spike_tick: 0,
        });

        metas.push(NodeMeta {
            concept_id: triple.id * 10 + 1,
            edge_start: 0,
            edge_len: 0,
            flags: ReadOnlyBase as u16,
            base_potential: 0.10,
            base_salience_q16: RESTING_SALIENCE_Q16,
            plasticity_flags: 0,
            tag: triple.layer,
            last_spike_tick: 0,
        });

        edges.push(SynapseEdge {
            target_idx: effect_idx as u32,
            weight_q15: 16_384, // 0.50 frozen associative link
            delay_ticks: 1,
            plasticity_flags: 0,
        });
    }

    write_hdc_file(out_hdc_path, &vectors, &metas, &edges)?;
    Ok(triple_count)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Feedback {
    ThumbsUp,
    ThumbsDown,
    Skip,
}

impl Feedback {
    pub fn parse_input(line: &str) -> Option<Self> {
        match line.trim() {
            "1" => Some(Self::ThumbsUp),
            "0" => Some(Self::ThumbsDown),
            "" => Some(Self::Skip),
            _ => None,
        }
    }
}

#[derive(Clone, Debug)]
pub struct QueryResponse {
    pub concept_id: u64,
    pub resonance: f32,
    pub text: String,
    pub query_hv: HyperVector10k,
}

/// Interactive runtime session pairing immutable `base.hdc` with plastic `personal.hdc`.
pub struct PeesoSession {
    base_mmap: HdcMmap,
    personal_path: PathBuf,
    seed: SeedGraphSpec,
    kernel: SnnKernel,
    last_query: Option<QueryResponse>,
}

impl PeesoSession {
    pub fn open(
        base_path: &Path,
        personal_path: &Path,
        seed_path: &Path,
        trace: bool,
    ) -> io::Result<Self> {
        let base_mmap = HdcMmap::open(base_path)?;
        if (base_mmap.superblock().flags & SUPERBLOCK_FLAG_READ_ONLY_BASE) == 0 {
            return Err(Error::new(
                ErrorKind::InvalidData,
                "base.hdc missing ReadOnlyBase superblock flag",
            ));
        }

        let seed = SeedGraphSpec::from_file(seed_path)?;
        let mut kernel = SnnKernel::new(trace);

        if personal_path.exists() {
            let personal_mmap = HdcMmap::open(personal_path)?;
            kernel.load_personal_hdc(&personal_mmap);
        } else {
            kernel.save_personal_hdc(personal_path)?;
        }

        Ok(Self {
            base_mmap,
            personal_path: personal_path.to_path_buf(),
            seed,
            kernel,
            last_query: None,
        })
    }

    pub fn query(&mut self, input: &str) -> Option<QueryResponse> {
        let query_hv = self.seed.pack.encode_query(input);
        self.kernel.stimulate(&query_hv, &self.base_mmap);
        self.kernel.apply_personal_bridges(&query_hv, &self.base_mmap);
        self.kernel.tick(&self.base_mmap);

        let realized = self
            .seed
            .pack
            .realize_hot_for_query(&self.kernel, &query_hv, "text")
            .map(|(concept_id, resonance, text)| QueryResponse {
                concept_id,
                resonance,
                text,
                query_hv,
            });
        self.last_query = realized.clone();
        realized
    }

    pub fn apply_feedback(&mut self, feedback: Feedback) -> io::Result<Option<f32>> {
        let Some(last) = self.last_query.take() else {
            return Ok(None);
        };
        let updated = match feedback {
            Feedback::ThumbsUp => {
                let weight = self.kernel.reward_ltp(last.query_hv, last.concept_id);
                self.kernel.save_personal_hdc(&self.personal_path)?;
                Some(weight)
            }
            Feedback::ThumbsDown => {
                let weight = self.kernel.penalize_ltd(last.query_hv, last.concept_id);
                self.kernel.save_personal_hdc(&self.personal_path)?;
                Some(weight)
            }
            Feedback::Skip => None,
        };
        Ok(updated)
    }

    pub fn kernel(&self) -> &SnnKernel {
        &self.kernel
    }

    pub fn base_mmap(&self) -> &HdcMmap {
        &self.base_mmap
    }

    pub fn concept_resonance(&self, concept_id: u64) -> f32 {
        self.kernel.concept_resonance(concept_id)
    }
}
