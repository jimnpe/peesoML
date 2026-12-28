//! Per-edge provenance written by the ConceptNet compiler (`<image>.edgeinfo` and
//! `<image>.datasets`): how many distinct sources agree on a fact, and which datasets and
//! licences it came from, and the WordNet senses of its two concepts. Records are read on
//! demand (24 bytes each; 8 in the first format, without senses); nothing is loaded whole.

use fs_err::{self as fs, File};
use std::io::{self, Read};
use fs_err::os::unix::fs::FileExt;
use std::path::Path;

const MAGIC_V1: &[u8; 8] = b"PEEDGEI1";
const MAGIC_V2: &[u8; 8] = b"PEEDGEI2";

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EdgeInfo {
    pub sources: u16,
    pub datasets: u32,
    pub licenses: u16,
    pub start_senses: u64,
    pub end_senses: u64,
}

#[derive(Default)]
pub struct Provenance {
    file: Option<File>,
    count: u64,
    record: u64,
    datasets: Vec<String>,
    licenses: Vec<String>,
    /// WordNet sense tags (`n/wn/animal`), by bit.
    pub senses: Vec<String>,
}

/// Readable names for ConceptNet's dataset ids (unknown ids are shown as they are).
fn dataset_name(id: &str) -> String {
    let known = [
        ("/d/conceptnet/4", "Open Mind Common Sense"),
        ("/d/wordnet", "WordNet"),
        ("/d/verbosity", "Verbosity"),
        ("/d/wiktionary", "Wiktionary"),
        ("/d/dbpedia", "DBpedia"),
        ("/d/umbel", "UMBEL"),
        ("/d/opencyc", "OpenCyc"),
        ("/d/jmdict", "JMdict"),
        ("/d/globalmind", "GlobalMind"),
        ("/d/emoji", "Unicode emoji data"),
        ("/d/kyoto_yahoo", "Kyoto Yahoo"),
        ("/d/cc_cedict", "CC-CEDICT"),
        ("/d/ptt_petgame", "PTT Pet Game"),
        ("/d/nadya.jp", "nadya.jp"),
    ];
    known.iter().find(|(p, _)| id.starts_with(p)).map_or_else(|| id.to_string(), |(_, n)| (*n).to_string())
}

fn license_name(id: &str) -> String {
    match id {
        "cc:by/4.0" => "CC BY 4.0".into(),
        "cc:by-sa/4.0" => "CC BY-SA 4.0".into(),
        other => other.to_string(),
    }
}

impl Provenance {
    /// Opens the sidecars when both exist; otherwise an empty provenance (credit falls back
    /// to the image's `.source`).
    pub fn open(image: &Path) -> io::Result<Self> {
        let (info, tables) = (format!("{}.edgeinfo", image.display()), format!("{}.datasets", image.display()));
        if !Path::new(&info).exists() || !Path::new(&tables).exists() {
            return Ok(Self::default());
        }
        let mut file = File::open(&info)?;
        let mut head = [0u8; 16];
        file.read_exact(&mut head)?;
        let record = match &head[..8] {
            m if m == MAGIC_V1 => 8,
            m if m == MAGIC_V2 => 24,
            _ => return Err(io::Error::new(io::ErrorKind::InvalidData, format!("{info}: not an edge-info file"))),
        };
        let count = u64::from_le_bytes(head[8..].try_into().unwrap());
        let (mut datasets, mut licenses, mut senses) = (Vec::new(), Vec::new(), Vec::new());
        for line in fs::read_to_string(&tables)?.lines() {
            let mut c = line.splitn(3, '\t');
            match (c.next(), c.next(), c.next()) {
                (Some("dataset"), Some(_), Some(n)) => datasets.push(dataset_name(n)),
                (Some("license"), Some(_), Some(n)) => licenses.push(license_name(n)),
                (Some("sense"), Some(_), Some(n)) => senses.push(n.to_string()),
                _ => {}
            }
        }
        Ok(Self { file: Some(file), count, record, datasets, licenses, senses })
    }

    pub fn get(&self, edge: u64) -> Option<EdgeInfo> {
        let file = self.file.as_ref()?;
        if edge >= self.count {
            return None;
        }
        let mut b = [0u8; 24];
        let n = self.record as usize;
        file.read_exact_at(&mut b[..n], 16 + self.record * edge).ok()?;
        let u64_at = |i: usize| u64::from_le_bytes(b[i..i + 8].try_into().unwrap());
        Some(EdgeInfo {
            sources: u16::from_le_bytes([b[0], b[1]]),
            datasets: u32::from_le_bytes([b[2], b[3], b[4], b[5]]),
            licenses: u16::from_le_bytes([b[6], b[7]]),
            start_senses: u64_at(8),
            end_senses: u64_at(16),
        })
    }

    /// `base (datasets; licences)`, e.g. "ConceptNet 5.7 (WordNet; CC BY 4.0)".
    pub fn credit(&self, base: &str, info: &EdgeInfo) -> String {
        let pick = |mask: u32, names: &[String]| -> Vec<String> {
            names.iter().enumerate().filter(|(i, _)| *i < 32 && mask & (1 << i) != 0).map(|(_, n)| n.clone()).collect()
        };
        let (d, l) = (pick(info.datasets, &self.datasets), pick(u32::from(info.licenses), &self.licenses));
        if d.is_empty() {
            return base.to_string();
        }
        let licence = if l.is_empty() { "licence unknown".to_string() } else { l.join(", ") };
        format!("{base} ({}; {licence})", d.join(", "))
    }
}
