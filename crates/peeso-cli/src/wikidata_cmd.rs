//! `peeso-cli wikidata-fetch` (the only networked step: bounded, rate-limited, cached SPARQL)
//! and `peeso-cli compile-wikidata` (offline: cache → `wikidata.hdc`).

use fs_err as fs;
use std::io;
use std::path::PathBuf;
use std::process;

use wikidata::compile::compile_with_list;
use wikidata::fetch::{Cache, Wdqs, fetch};
use wikidata::parse_roots;

pub const USAGE: &str = "  peeso-cli wikidata-fetch [--roots data/wikidata/roots.tsv] [--cache wikidata_cache] [--contact <your contact for the User-Agent>]\n  peeso-cli compile-wikidata [--roots data/wikidata/roots.tsv] [--cache wikidata_cache] [--out wikidata.hdc] [--list-facts facts.tsv]\n  peeso-cli wikidata-fetch --wide [--cache wikidata_cache]   people, places, organisations and works\n  peeso-cli compile-wikidata --wide [--cache wikidata_cache] --out world.almanac [--never-say data/wikidata/never-say.tsv]   (then chat --almanac world.almanac)";

pub fn run(cmd: &str, args: &[String]) -> io::Result<()> {
    let (mut roots, mut cache, mut out, mut contact, mut list) = (PathBuf::from("data/wikidata/roots.tsv"), PathBuf::from("wikidata_cache"), PathBuf::from("wikidata.hdc"), None, None);
    let mut never = PathBuf::from("data/wikidata/never-say.tsv");
    let wide = args.iter().any(|a| a == "--wide");
    let args: Vec<String> = args.iter().filter(|a| *a != "--wide").cloned().collect();
    for pair in args.chunks(2) {
        let [flag, v] = pair else {
            eprintln!("{} needs a value", pair[0]);
            process::exit(2);
        };
        match flag.as_str() {
            "--roots" => roots = PathBuf::from(v),
            "--cache" => cache = PathBuf::from(v),
            "--out" => out = PathBuf::from(v),
            "--never-say" => never = PathBuf::from(v),
            "--contact" => contact = Some(v.clone()),
            "--list-facts" => list = Some(PathBuf::from(v)),
            other => {
                eprintln!("Unknown option: {other}");
                process::exit(2);
            }
        }
    }
    if cmd == "wikidata-fetch" && wide {
        let (sent, cached) = wikidata::wide::fetch(&Cache::new(&cache), &mut Wdqs::new(contact.as_deref()))?;
        println!("Wikidata people, places, dates and counts: {sent} queries sent, {cached} answered from the cache -> {}", cache.display());
        return Ok(());
    }
    if cmd == "wikidata-fetch" {
        let roots = parse_roots(&fs::read_to_string(&roots)?);
        let mut ep = Wdqs::new(contact.as_deref());
        let s = fetch(&roots, &Cache::new(&cache), &mut ep)?;
        println!("Wikidata fetch: {} items, {} queries sent, {} answered from the cache ({} items under excluded roots) -> {}", s.items, s.queries_sent, s.queries_cached, s.excluded, cache.display());
        return Ok(());
    }
    if wide {
        if !never.exists() {
            return Err(io::Error::new(io::ErrorKind::NotFound, format!("no \"never say\" list at {}: name one with --never-say", never.display())));
        }
        let s = wikidata::wide_build::compile(&cache, &out, &almanac::Never::open(&never)?)?;
        println!("Compiled the almanac from Wikidata (CC0 1.0, fetched {} to {}): {} items, {} other names, {:?}, {} people under 18 left out, {} living people with only a year of birth, {} deaths too recent to tell, {} odd countries left out, {} founders held back (listed in {}) -> {} ({:.1} MB)", s.fetched.0, s.fetched.1, s.items, s.names, s.per_property, s.under_18, s.year_only, s.recent_deaths, s.odd_countries, s.held.len(), wikidata::wide_build::held_path(&out).display(), out.display(), fs::metadata(&out)?.len() as f64 / 1e6);
        if !s.missing.is_empty() {
            eprintln!("{} answers are missing from the cache (first: {}): run wikidata-fetch --wide again to fetch them", s.missing.len(), s.missing[0]);
        }
        return Ok(());
    }
    let roots = parse_roots(&fs::read_to_string(&roots)?);
    let s = compile_with_list(&cache, &roots, &out, list.as_deref())?;
    let size = fs::metadata(&out)?.len() + ["names", "source", "edgecredits", "sitelinks"].iter().filter_map(|x| fs::metadata(format!("{}.{x}", out.display())).ok()).map(|m| m.len()).sum::<u64>();
    println!(
        "Compiled Wikidata (CC0 1.0, fetched {} to {}): {} items ({} left out as excluded), {} aliases, {} nodes, {} edges {:?}, {} statements skipped (value has no English or mul label), {} label collisions, {} English Wikipedia sitelinks -> {} ({:.1} MB with sidecars)",
        s.fetched.0, s.fetched.1, s.items, s.excluded_items, s.aliases, s.nodes, s.edges, s.per_relation, s.statements_without_label, s.name_collisions, s.sitelinks, out.display(), size as f64 / 1e6
    );
    Ok(())
}
