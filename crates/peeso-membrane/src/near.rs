//! What ConceptNet says around the words it links out, with a mark on what it took from WordNet:
//! such facts may give the dictionary match away, so results are reported with and without them.

use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::{self, BufRead, BufReader, BufWriter, Write};
use std::path::Path;

use flate2::read::MultiGzDecoder;

/// One fact seen from one of its ends.
#[derive(Clone, Debug, PartialEq)]
pub struct Near {
    /// The URI on this side, which may name a sense.
    pub uri: String,
    pub relation: String,
    /// `true` when this side is the fact's subject.
    pub from: bool,
    pub other: String,
    pub wordnet: bool,
}

pub fn word(uri: &str) -> String {
    uri.split('/').nth(3).unwrap_or("").replace('_', " ")
}

/// Streams the dump and keeps the English facts about the words of `links`' entries.
pub fn collect(dump: &Path, links: &Path, out: &Path) -> io::Result<usize> {
    let wanted: HashSet<String> = fs::read_to_string(links)?.lines().filter_map(|l| l.split('/').nth(3)).map(|w| w.split('\t').next().unwrap_or(w).to_string()).collect();
    let mut w = BufWriter::new(File::create(out)?);
    let mut n = 0;
    for line in BufReader::new(MultiGzDecoder::new(File::open(dump)?)).lines() {
        let line = line?;
        let c: Vec<&str> = line.splitn(5, '\t').collect();
        let [_, relation, from, to, info] = c[..] else { continue };
        if !from.starts_with("/c/en/") || !to.starts_with("/c/en/") {
            continue;
        }
        let mark = if info.contains("wordnet") { "wordnet" } else { "" };
        let relation = relation.trim_start_matches("/r/");
        for (a, b, side) in [(from, to, ">"), (to, from, "<")] {
            if a.split('/').nth(3).is_some_and(|x| wanted.contains(x)) {
                writeln!(w, "{a}\t{relation}\t{side}\t{}\t{mark}", word(b))?;
                n += 1;
            }
        }
    }
    w.flush()?;
    Ok(n)
}

/// The collected facts by word.
pub fn read(path: &Path) -> io::Result<HashMap<String, Vec<Near>>> {
    let mut out: HashMap<String, Vec<Near>> = HashMap::new();
    for line in BufReader::new(File::open(path)?).lines() {
        let line = line?;
        let c: Vec<&str> = line.split('\t').collect();
        let [uri, relation, side, other, mark] = c[..] else { continue };
        out.entry(word(uri)).or_default().push(Near { uri: uri.into(), relation: relation.into(), from: side == ">", other: other.into(), wordnet: mark == "wordnet" });
    }
    Ok(out)
}
