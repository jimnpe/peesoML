//! FlyHash settings: expansion factor, active fraction, inputs per unit and seed. Read from a
//! small `key = value` file (see `data/flyhash.conf`) so they are config, not code.

use std::collections::HashMap;
use std::io;
use std::path::Path;

/// One FlyHash setup.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FlyConfig {
    /// Units per input dimension (outputs = expansion × input dim).
    pub expansion: usize,
    /// Percent of units kept active by winner-take-all.
    pub active_percent: f64,
    /// Inputs each unit sums.
    pub inputs: usize,
    pub seed: u64,
}

impl Default for FlyConfig {
    /// jim's starting point: 20× expansion, 5% active, 6 inputs per unit.
    fn default() -> Self {
        Self { expansion: 20, active_percent: 5.0, inputs: 6, seed: 0xF1A5_4A54 }
    }
}

impl FlyConfig {
    pub fn outputs(&self, input_dim: usize) -> usize {
        self.expansion.max(1) * input_dim
    }

    pub fn active(&self, outputs: usize) -> usize {
        ((outputs as f64 * self.active_percent / 100.0).round() as usize).clamp(1, outputs.max(1))
    }

    pub fn to_line(&self) -> String {
        format!("expansion={} active_percent={} inputs={} seed={}", self.expansion, self.active_percent, self.inputs, self.seed)
    }

    pub fn from_line(line: &str) -> Result<Self, String> {
        let mut cfg = Self::default();
        for part in line.split_whitespace() {
            let (k, v) = part.split_once('=').ok_or_else(|| format!("bad setting {part}"))?;
            cfg.set(k, v)?;
        }
        Ok(cfg)
    }

    fn set(&mut self, key: &str, v: &str) -> Result<(), String> {
        let bad = || format!("{key}: bad value {v}");
        match key {
            "expansion" => self.expansion = v.parse().map_err(|_| bad())?,
            "active_percent" => self.active_percent = v.parse().map_err(|_| bad())?,
            "inputs" => self.inputs = v.parse().map_err(|_| bad())?,
            "seed" => self.seed = v.parse().map_err(|_| bad())?,
            _ => return Err(format!("unknown setting {key}")),
        }
        Ok(())
    }
}

/// The two setups in a config file: `words.*` (part A, trigram codes of concept names) and
/// `vectors.*` (part B, codes of hypervectors), plus their extra knobs.
#[derive(Clone, Debug, PartialEq)]
pub struct FlyFile {
    pub words: FlyConfig,
    /// Hashed trigram input dimension for word codes.
    pub word_inputs: usize,
    /// Candidates handed to the fuzzy scorer.
    pub word_shortlist: usize,
    pub vectors: FlyConfig,
    /// Candidates re-ranked by exact Hamming similarity.
    pub vector_shortlist: usize,
}

impl Default for FlyFile {
    fn default() -> Self {
        Self { words: FlyConfig::default(), word_inputs: 1024, word_shortlist: 32, vectors: FlyConfig::default(), vector_shortlist: 200 }
    }
}

impl FlyFile {
    pub fn parse(text: &str) -> Result<Self, String> {
        let mut f = Self::default();
        let mut seen = HashMap::new();
        for raw in text.lines() {
            let line = raw.split('#').next().unwrap_or("").trim();
            if line.is_empty() {
                continue;
            }
            let (k, v) = line.split_once('=').ok_or_else(|| format!("bad line: {raw}"))?;
            let (k, v) = (k.trim(), v.trim());
            if seen.insert(k.to_string(), ()).is_some() {
                return Err(format!("{k} set twice"));
            }
            let bad = || format!("{k}: bad value {v}");
            match k.split_once('.') {
                Some(("words", "trigram_inputs")) => f.word_inputs = v.parse().map_err(|_| bad())?,
                Some(("words", "shortlist")) => f.word_shortlist = v.parse().map_err(|_| bad())?,
                Some(("vectors", "shortlist")) => f.vector_shortlist = v.parse().map_err(|_| bad())?,
                Some(("words", key)) => f.words.set(key, v)?,
                Some(("vectors", key)) => f.vectors.set(key, v)?,
                _ => return Err(format!("unknown setting {k}")),
            }
        }
        Ok(f)
    }

    /// Reads a config file; with no path, the defaults.
    pub fn load(path: Option<&Path>) -> io::Result<Self> {
        match path {
            None => Ok(Self::default()),
            Some(p) => Self::parse(&std::fs::read_to_string(p)?)
                .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, format!("{}: {e}", p.display()))),
        }
    }
}
