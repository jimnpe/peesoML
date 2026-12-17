pub mod catalog;
pub mod lod;
pub mod teach;

use std::io::{self, Error, ErrorKind};
use std::path::{Path, PathBuf};

use codec_lang::seed::SeedGraphSpec;
use codec_lang::{LangRulePack, RealizeRule};
use hdc_math::HyperVector10k;
use snn_kernel::SnnKernel;
use storage_mmap::{
    HdcMmap, NodeMeta, RESTING_SALIENCE_Q16, ReadOnlyBase, SUPERBLOCK_FLAG_READ_ONLY_BASE,
    SynapseEdge, write_hdc_file,
};

pub use lod::{LodCompileStats, compile_lod, hash_uri};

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

/// Interactive runtime session composing `base.hdc`, optional `lod_base.hdc`, and `personal.hdc`.
pub struct PeesoSession {
    base_mmap: HdcMmap,
    lod_mmap: Option<HdcMmap>,
    personal_path: PathBuf,
    seed: SeedGraphSpec,
    personal_pack: LangRulePack,
    kernel: SnnKernel,
    last_query: Option<QueryResponse>,
    last_unmatched: Option<(HyperVector10k, String)>,
}

impl PeesoSession {
    pub fn open(base_path: &Path, personal_path: &Path, seed_path: &Path, trace: bool) -> io::Result<Self> {
        Self::open_with_lod(base_path, None, personal_path, seed_path, trace)
    }

    pub fn open_with_lod(
        base_path: &Path,
        lod_path: Option<&Path>,
        personal_path: &Path,
        seed_path: &Path,
        trace: bool,
    ) -> io::Result<Self> {
        let base_mmap = HdcMmap::open(base_path)?;
        if (base_mmap.superblock().flags & SUPERBLOCK_FLAG_READ_ONLY_BASE) == 0 {
            return Err(Error::new(ErrorKind::InvalidData, "base.hdc missing ReadOnlyBase flag"));
        }
        let mut seed = if seed_path.exists() {
            SeedGraphSpec::from_file(seed_path)?
        } else if lod_path.is_some() {
            SeedGraphSpec::default()
        } else {
            return SeedGraphSpec::from_file(seed_path).map(|_| unreachable!());
        };
        let lod_mmap = match lod_path {
            Some(lp) => {
                let mmap = HdcMmap::open(lp)?;
                if (mmap.superblock().flags & SUPERBLOCK_FLAG_READ_ONLY_BASE) == 0 {
                    return Err(Error::new(ErrorKind::InvalidData, "lod_base.hdc missing ReadOnlyBase flag"));
                }
                let sidecar = PathBuf::from(format!("{}.lang", lp.display()));
                let alt_sidecar = lp.with_extension("lang");
                let pack_path = sidecar.exists().then_some(sidecar).or_else(|| alt_sidecar.exists().then_some(alt_sidecar));
                if let Some(p) = pack_path {
                    seed.pack.merge(LangRulePack::from_file(&p)?);
                }
                Some(mmap)
            }
            None => None,
        };
        let mut kernel = SnnKernel::new(trace);
        if lod_mmap.is_some() {
            kernel.synaptic_gain = 1.5;
        }
        let mut personal_pack = LangRulePack { lang: "en".to_string(), ..Default::default() };
        if personal_path.exists() {
            let personal_mmap = HdcMmap::open(personal_path)?;
            kernel.load_personal_hdc(&personal_mmap);
            let pl_path = teach::personal_lang_path(personal_path);
            if pl_path.exists() {
                personal_pack = LangRulePack::from_file(&pl_path)?;
                seed.pack.merge(personal_pack.clone());
            }
        } else {
            kernel.save_personal_hdc(personal_path)?;
        }
        Ok(Self {
            base_mmap, lod_mmap, personal_path: personal_path.to_path_buf(), seed, personal_pack,
            kernel, last_query: None, last_unmatched: None,
        })
    }

    pub fn query(&mut self, input: &str) -> Option<QueryResponse> {
        let start_tick = self.kernel.current_tick + 1;
        let query_hv = self.seed.pack.encode_query(input);
        self.kernel.stimulate(&query_hv, &self.base_mmap);

        if let Some(ref lod) = self.lod_mmap {
            self.kernel.stimulate(&query_hv, lod);
            let colds = [&self.base_mmap, lod];
            self.kernel.apply_personal_bridges_multi(&query_hv, &colds);
            self.kernel.tick_multi(&colds);
            for _ in 0..2 {
                let has_pending = self.kernel.warm.nodes.iter().any(|n| {
                    n.potential >= self.kernel.firing_threshold && n.last_spike_tick < start_tick
                });
                if !has_pending {
                    break;
                }
                self.kernel.tick_multi(&colds);
            }
        } else {
            self.kernel.apply_personal_bridges(&query_hv, &self.base_mmap);
            self.kernel.tick(&self.base_mmap);
        }

        let realized = self
            .seed
            .pack
            .realize_hot_since(&self.kernel, &query_hv, "text", start_tick)
            .map(|(concept_id, resonance, text)| QueryResponse {
                concept_id,
                resonance,
                text,
                query_hv,
            });
        self.last_unmatched = if realized.is_none() {
            Some((query_hv, input.to_string()))
        } else {
            None
        };
        self.last_query = realized.clone();
        realized
    }

    /// Teaches a new `PlasticPersonal` concept on the fly and wires it into `personal.hdc`.
    pub fn teach(&mut self, spec_line: &str) -> io::Result<QueryResponse> {
        let rule = teach::parse_teach_spec(spec_line)?;
        for tok in &rule.tokens {
            self.seed.pack.bindings.insert(tok.clone(), tok.clone());
            self.personal_pack.bindings.insert(tok.clone(), tok.clone());
        }
        let snippet = format!("[Personal] {} -> {}: {}", rule.cause, rule.action, rule.explanation);
        let realize = RealizeRule {
            concept_id: rule.concept_id,
            target_lang: "text".to_string(),
            snippet: snippet.clone(),
        };
        self.seed.pack.realizations.push(realize.clone());
        self.personal_pack.realizations.push(realize);

        let cause_text = rule.cause.replace('_', " ");
        let cause_hv = self.seed.pack.encode_query(&cause_text);
        self.kernel.reward_ltp(cause_hv, rule.concept_id);

        if let Some((old_hv, raw_text)) = self.last_unmatched.take() {
            let re_hv = self.seed.pack.encode_query(&raw_text);
            self.kernel.reward_ltp(re_hv, rule.concept_id);
            self.kernel.reward_ltp(old_hv, rule.concept_id);
        }

        self.kernel
            .hot
            .promote(rule.concept_id, cause_hv, 1.0, self.kernel.current_tick);
        self.kernel.save_personal_hdc(&self.personal_path)?;
        teach::save_personal_lang(&self.personal_path, &self.personal_pack)?;

        Ok(QueryResponse {
            concept_id: rule.concept_id,
            resonance: 1.0,
            text: snippet,
            query_hv: cause_hv,
        })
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

    pub fn kernel(&self) -> &SnnKernel { &self.kernel }
    pub fn base_mmap(&self) -> &HdcMmap { &self.base_mmap }
    pub fn lod_mmap(&self) -> Option<&HdcMmap> { self.lod_mmap.as_ref() }
    pub fn concept_resonance(&self, concept_id: u64) -> f32 { self.kernel.concept_resonance(concept_id) }
}
