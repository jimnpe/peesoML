//! Where each compiled edge came from: ConceptNet's `dataset`, `license` and the distinct
//! `contributor`s of every assertion merged into it. Written next to the image as
//! `<out>.edgeinfo` (one 24-byte record per edge, in edge-table order) and `<out>.datasets`
//! (the dataset, license and WordNet sense tables), so answers can rank by agreeing sources,
//! credit each fact's own dataset and license, and group a concept's facts by sense.

use std::collections::HashMap;
use std::fs::File;
use std::io::{self, BufWriter, Write};
use std::path::Path;

pub const EDGEINFO_MAGIC: &[u8; 8] = b"PEEDGEI2";

/// Per-edge provenance while compiling.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EdgeInfo {
    /// Bit `i` = dataset `i` of the table.
    pub datasets: u32,
    pub licenses: u16,
    /// Hashes of the distinct contributors, sorted.
    pub contributors: Vec<u32>,
    /// Bit `i` = WordNet sense `i` of the sense table, for the edge's source and target.
    pub start_senses: u64,
    pub end_senses: u64,
}

impl EdgeInfo {
    pub fn merge(&mut self, other: &EdgeInfo) {
        self.datasets |= other.datasets;
        self.licenses |= other.licenses;
        self.start_senses |= other.start_senses;
        self.end_senses |= other.end_senses;
        self.contributors.extend_from_slice(&other.contributors);
        self.contributors.sort_unstable();
        self.contributors.dedup();
    }

    /// Agreeing sources: distinct contributors (at least one per assertion).
    pub fn sources(&self) -> u16 {
        u16::try_from(self.contributors.len().max(1)).unwrap_or(u16::MAX)
    }

    /// The same provenance for the reversed edge of a symmetric relation.
    pub fn reversed(&self) -> Self {
        Self { start_senses: self.end_senses, end_senses: self.start_senses, ..self.clone() }
    }
}

fn fnv32(s: &str) -> u32 {
    let mut h = 0x811C_9DC5u32;
    for &b in s.as_bytes() {
        h = (h ^ u32::from(b)).wrapping_mul(0x0100_0193);
    }
    h
}

/// Every value of `"key": "..."` in a ConceptNet `meta_json` column.
pub fn json_strings<'a>(json: &'a str, key: &str) -> Vec<&'a str> {
    let pat = format!("\"{key}\": \"");
    let mut out = Vec::new();
    let mut rest = json;
    while let Some(at) = rest.find(&pat) {
        rest = &rest[at + pat.len()..];
        if let Some(end) = rest.find('"') {
            out.push(&rest[..end]);
            rest = &rest[end..];
        }
    }
    out
}

/// Interned dataset and license names.
#[derive(Default)]
pub struct Tables {
    datasets: Vec<String>,
    licenses: Vec<String>,
    senses: Vec<String>,
    index: HashMap<(bool, String), u32>,
    sense_index: HashMap<String, u32>,
}

impl Tables {
    fn bit(&mut self, license: bool, name: &str, cap: usize) -> u32 {
        if let Some(&i) = self.index.get(&(license, name.to_string())) {
            return i;
        }
        let list = if license { &mut self.licenses } else { &mut self.datasets };
        if list.len() >= cap {
            return u32::MAX; // table full: not recorded rather than misattributed
        }
        list.push(name.to_string());
        let i = (list.len() - 1) as u32;
        self.index.insert((license, name.to_string()), i);
        i
    }

    /// Sense bit for a WordNet tag (0 when absent or when the 64-entry table is full).
    fn sense(&mut self, tag: Option<&str>) -> u64 {
        let Some(tag) = tag else { return 0 };
        if let Some(&i) = self.sense_index.get(tag) {
            return 1 << i;
        }
        if self.senses.len() >= 64 {
            return 0;
        }
        self.senses.push(tag.to_string());
        let i = (self.senses.len() - 1) as u32;
        self.sense_index.insert(tag.to_string(), i);
        1 << i
    }

    /// Provenance of one assertion from its `meta_json` and its concepts' sense tags.
    pub fn info(&mut self, meta_json: &str, start_sense: Option<&str>, end_sense: Option<&str>) -> EdgeInfo {
        let mut info = EdgeInfo { start_senses: self.sense(start_sense), end_senses: self.sense(end_sense), ..EdgeInfo::default() };
        for d in json_strings(meta_json, "dataset") {
            let b = self.bit(false, d, 32);
            if b != u32::MAX {
                info.datasets |= 1 << b;
            }
        }
        for l in json_strings(meta_json, "license") {
            let b = self.bit(true, l, 16);
            if b != u32::MAX {
                info.licenses |= 1 << b;
            }
        }
        info.contributors = json_strings(meta_json, "contributor").into_iter().map(fnv32).collect();
        info.contributors.sort_unstable();
        info.contributors.dedup();
        info
    }

    /// Writes `<out>.edgeinfo` and `<out>.datasets`.
    pub fn write(&self, out_hdc_path: &Path, edges: &[EdgeInfo]) -> io::Result<()> {
        let mut f = BufWriter::new(File::create(format!("{}.edgeinfo", out_hdc_path.display()))?);
        f.write_all(EDGEINFO_MAGIC)?;
        f.write_all(&(edges.len() as u64).to_le_bytes())?;
        for e in edges {
            f.write_all(&e.sources().to_le_bytes())?;
            f.write_all(&e.datasets.to_le_bytes())?;
            f.write_all(&e.licenses.to_le_bytes())?;
            f.write_all(&e.start_senses.to_le_bytes())?;
            f.write_all(&e.end_senses.to_le_bytes())?;
        }
        f.flush()?;
        let mut t = BufWriter::new(File::create(format!("{}.datasets", out_hdc_path.display()))?);
        for (i, d) in self.datasets.iter().enumerate() {
            writeln!(t, "dataset\t{i}\t{d}")?;
        }
        for (i, l) in self.licenses.iter().enumerate() {
            writeln!(t, "license\t{i}\t{l}")?;
        }
        for (i, s) in self.senses.iter().enumerate() {
            writeln!(t, "sense\t{i}\t{s}")?;
        }
        t.flush()
    }
}
