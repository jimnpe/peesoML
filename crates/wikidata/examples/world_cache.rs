//! Writes a small, complete cache of the wide import, for `scripts/check-world-build.sh`, and
//! prints a question only that import can answer, and its answer.
//!   cargo run -p wikidata --example world_cache -- <folder>

#[path = "../../../tests/support/world.rs"]
mod world;

use std::io;
use std::path::PathBuf;

use wikidata::fetch::Cache;
use wikidata::wide;

fn main() -> io::Result<()> {
    let dir = std::env::args().nth(1).map(PathBuf::from).ok_or_else(|| io::Error::other("give the folder to write the cache to"))?;
    wide::fetch(&Cache::new(&dir), &mut world::Tiny)?;
    println!("{}\n{}", world::ASK.0, world::ASK.1);
    Ok(())
}
