mod base;
pub mod catalog;
pub mod conceptnet;
pub mod index;
pub mod lod;
pub mod teach;

use std::io::{self, Error, ErrorKind};
use std::path::{Path, PathBuf};

use codec_lang::seed::SeedGraphSpec;
use codec_lang::{LangRulePack, RealizeRule};
use hdc_math::HyperVector10k;
use snn_kernel::SnnKernel;
use storage_mmap::{HdcMmap, SUPERBLOCK_FLAG_READ_ONLY_BASE};

pub use base::compile_base;
pub use conceptnet::{ConceptNetOptions, ConceptNetStats, compile_conceptnet};
pub use index::{index_concepts, indexed_path};
pub use lod::{LodCompileStats, compile_lod, hash_uri};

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

/// Interactive runtime session composing `base.hdc`, any number of read-only LOD images
/// (`lod_base.hdc`, `conceptnet.hdc`, ...), and `personal.hdc`.
pub struct PeesoSession {
    base_mmap: HdcMmap,
    lod_mmaps: Vec<HdcMmap>,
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
        let lods: Vec<&Path> = lod_path.into_iter().collect();
        Self::open_with_lods(base_path, &lods, personal_path, seed_path, trace)
    }

    /// Opens a session that ticks across `base.hdc`, every image in `lod_paths`, and `personal.hdc`.
    /// Each LOD image's `<image>.lang` (or `<stem>.lang`) sidecar is merged into the rule pack.
    pub fn open_with_lods(
        base_path: &Path,
        lod_paths: &[&Path],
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
        } else if !lod_paths.is_empty() {
            SeedGraphSpec::default()
        } else {
            return SeedGraphSpec::from_file(seed_path).map(|_| unreachable!());
        };
        let mut lod_mmaps = Vec::with_capacity(lod_paths.len());
        for lp in lod_paths {
            let mmap = HdcMmap::open(lp)?;
            if (mmap.superblock().flags & SUPERBLOCK_FLAG_READ_ONLY_BASE) == 0 {
                let msg = format!("{} missing ReadOnlyBase flag", lp.display());
                return Err(Error::new(ErrorKind::InvalidData, msg));
            }
            let sidecar = PathBuf::from(format!("{}.lang", lp.display()));
            let alt_sidecar = lp.with_extension("lang");
            let pack_path = sidecar.exists().then_some(sidecar).or_else(|| alt_sidecar.exists().then_some(alt_sidecar));
            if let Some(p) = pack_path {
                // Earlier packs (seed first) keep precedence over a sidecar's lexical bindings.
                let mut pack = LangRulePack::from_file(&p)?;
                pack.bindings.retain(|surface, _| !seed.pack.bindings.contains_key(surface));
                seed.pack.merge(pack);
            }
            lod_mmaps.push(mmap);
        }
        let mut kernel = SnnKernel::new(trace);
        if !lod_mmaps.is_empty() {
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
            let _leave = maintenance::writing()?;
            kernel.save_personal_hdc(personal_path)?;
        }
        Ok(Self {
            base_mmap, lod_mmaps, personal_path: personal_path.to_path_buf(), seed, personal_pack,
            kernel, last_query: None, last_unmatched: None,
        })
    }

    pub fn query(&mut self, input: &str) -> Option<QueryResponse> {
        let start_tick = self.kernel.current_tick + 1;
        let query_hv = self.seed.pack.encode_query(input);
        self.kernel.stimulate(&query_hv, &self.base_mmap);

        if !self.lod_mmaps.is_empty() {
            let colds: Vec<&HdcMmap> = std::iter::once(&self.base_mmap).chain(&self.lod_mmaps).collect();
            for lod in &colds[1..] {
                self.kernel.stimulate(&query_hv, lod);
            }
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
        let _leave = maintenance::writing()?;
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
        let _leave = maintenance::writing()?;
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
    pub fn lod_mmap(&self) -> Option<&HdcMmap> { self.lod_mmaps.first() }
    pub fn lod_mmaps(&self) -> &[HdcMmap] { &self.lod_mmaps }
    pub fn concept_resonance(&self, concept_id: u64) -> f32 { self.kernel.concept_resonance(concept_id) }
}
