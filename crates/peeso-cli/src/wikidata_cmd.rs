//! `peeso-cli wikidata-fetch` (the only networked step: bounded, rate-limited, cached SPARQL)
//! and `peeso-cli compile-wikidata` (offline: cache → `wikidata.hdc`).

use std::fs;
use std::io;
use std::path::PathBuf;
use std::process;

use wikidata::compile::compile_with_list;
use wikidata::fetch::{Cache, Wdqs, fetch};
use wikidata::parse_roots;

pub const USAGE: &str = "  peeso-cli wikidata-fetch [--roots data/wikidata/roots.tsv] [--cache wikidata_cache] [--contact <your contact for the User-Agent>]\n  peeso-cli compile-wikidata [--roots data/wikidata/roots.tsv] [--cache wikidata_cache] [--out wikidata.hdc] [--list-facts facts.tsv]";

pub fn run(cmd: &str, args: &[String]) -> io::Result<()> {
    let (mut roots, mut cache, mut out, mut contact, mut list) = (PathBuf::from("data/wikidata/roots.tsv"), PathBuf::from("wikidata_cache"), PathBuf::from("wikidata.hdc"), None, None);
    for pair in args.chunks(2) {
        let [flag, v] = pair else {
            eprintln!("{} needs a value", pair[0]);
            process::exit(2);
        };
        match flag.as_str() {
            "--roots" => roots = PathBuf::from(v),
            "--cache" => cache = PathBuf::from(v),
            "--out" => out = PathBuf::from(v),
            "--contact" => contact = Some(v.clone()),
            "--list-facts" => list = Some(PathBuf::from(v)),
            other => {
                eprintln!("Unknown option: {other}");
                process::exit(2);
            }
        }
    }
    let roots = parse_roots(&fs::read_to_string(&roots)?);
    if cmd == "wikidata-fetch" {
        let mut ep = Wdqs::new(contact.as_deref());
        let s = fetch(&roots, &Cache::new(&cache), &mut ep)?;
        println!("Wikidata fetch: {} items, {} queries sent, {} answered from the cache ({} items under excluded roots) -> {}", s.items, s.queries_sent, s.queries_cached, s.excluded, cache.display());
        return Ok(());
    }
    let s = compile_with_list(&cache, &roots, &out, list.as_deref())?;
    let size = fs::metadata(&out)?.len() + ["names", "source", "edgecredits", "sitelinks"].iter().filter_map(|x| fs::metadata(format!("{}.{x}", out.display())).ok()).map(|m| m.len()).sum::<u64>();
    println!(
        "Compiled Wikidata (CC0 1.0, fetched {} to {}): {} items ({} left out as excluded), {} aliases, {} nodes, {} edges {:?}, {} statements skipped (value has no English or mul label), {} label collisions, {} English Wikipedia sitelinks -> {} ({:.1} MB with sidecars)",
        s.fetched.0, s.fetched.1, s.items, s.excluded_items, s.aliases, s.nodes, s.edges, s.per_relation, s.statements_without_label, s.name_collisions, s.sitelinks, out.display(), size as f64 / 1e6
    );
    Ok(())
}
