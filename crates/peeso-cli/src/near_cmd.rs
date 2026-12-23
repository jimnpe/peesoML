//! `peeso-cli compile-near`: `<image>.near`, each word's closest concepts by ConceptNet
//! Numberbatch, for "Did you mean …?".

use std::fs::File;
use std::io::{self, BufRead, BufReader};
use std::path::{Path, PathBuf};

use answer::graph::Graph;
use answer::near;
use flate2::read::MultiGzDecoder;
use storage_mmap::Relation;

pub const USAGE: &str = "  peeso-cli compile-near --numberbatch numberbatch-en-19.08.txt.gz --concepts conceptnet.hdc   (writes <image>.near; ConceptNet Numberbatch is CC BY-SA 4.0)";

/// Neighbours kept per word: many of them lack the fact a question needs.
const KEEP: usize = 20;
/// A concept with none of these says nothing to a question.
const USEFUL: [Relation; 7] = [Relation::IsA, Relation::UsedFor, Relation::AtLocation, Relation::Causes, Relation::HasProperty, Relation::CapableOf, Relation::PartOf];

pub fn run(args: &[String]) -> io::Result<()> {
    let get = |flag: &str| args.iter().position(|a| a == flag).and_then(|i| args.get(i + 1));
    let (Some(from), Some(image)) = (get("--numberbatch"), get("--concepts")) else {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, format!("usage:\n{USAGE}")));
    };
    let graph = Graph::open(Path::new(image))?;
    let file = File::open(from)?;
    let text: Box<dyn BufRead> = if from.ends_with(".gz") { Box::new(BufReader::new(MultiGzDecoder::new(file))) } else { Box::new(BufReader::new(file)) };
    let out: PathBuf = near::path_of(Path::new(image));
    let useful = |w: &str| graph.resolve_exact(w).is_some_and(|id| graph.degree(id) > 0 && !graph.outgoing(id, &USEFUL).is_empty());
    let threads = std::thread::available_parallelism().map_or(1, usize::from);
    let built = near::build(text, useful, &out, KEEP, threads)?;
    println!("{} words, {} of them concepts with facts -> {}", built.words, built.concepts, out.display());
    Ok(())
}
