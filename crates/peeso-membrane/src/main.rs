//! `peeso-membrane`: builds the solar graph. Its own program, so `peeso-cli` is unchanged.

use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process;

use peeso_membrane::image::{Graph, Source};
use peeso_membrane::{fetch, solar_usgs, solar_wikidata};
use wikidata::fetch::{Cache, ENDPOINT, Wdqs, today};
use wikidata::parse_roots;

const USAGE: &str = "usage:
  peeso-membrane fetch [--roots data/membrane/solar-roots.tsv] [--cache solar_cache]
  peeso-membrane compile-wikidata [--cache solar_cache] [--out solar-wikidata.hdc]
  peeso-membrane compile-usgs --kml <folder> [--bodies data/membrane/usgs-bodies.tsv] [--out solar-usgs.hdc]";

fn fail(why: &str) -> ! {
    eprintln!("{why}\n{USAGE}");
    process::exit(2)
}

fn report(what: &str, g: &Graph, out: &Path) {
    let mut numbers: BTreeMap<&str, usize> = BTreeMap::new();
    for n in &g.numbers {
        *numbers.entry(&n.measure).or_default() += 1;
    }
    println!("{what}: {} nodes, {} edges {:?}, {} numbers {numbers:?}, {} IDs kept apart as the answer key -> {}", g.keys.len(), g.edges.len(), g.counts(), g.numbers.len(), g.key.len(), out.display());
}

/// First and last date in the cache's manifest.
fn dates(cache: &Path) -> String {
    let text = fs::read_to_string(cache.join("manifest.tsv")).unwrap_or_default();
    let mut d: Vec<&str> = text.lines().filter_map(|l| l.split('\t').nth(1)).collect();
    d.sort_unstable();
    format!("{} to {}", d.first().unwrap_or(&"unknown"), d.last().unwrap_or(&"unknown"))
}

fn main() -> io::Result<()> {
    let args: Vec<String> = env::args().skip(1).collect();
    let Some((cmd, rest)) = args.split_first() else { fail("no command") };
    let mut opt: BTreeMap<&str, &str> = BTreeMap::new();
    for pair in rest.chunks(2) {
        let [flag, v] = pair else { fail(&format!("{} needs a value", pair[0])) };
        opt.insert(flag, v);
    }
    let path = |flag: &str, default: &str| PathBuf::from(opt.get(flag).copied().unwrap_or(default));
    let cache = path("--cache", "solar_cache");
    match cmd.as_str() {
        "fetch" => {
            let roots = parse_roots(&fs::read_to_string(path("--roots", "data/membrane/solar-roots.tsv"))?);
            let n = fetch::fetch(&roots, &Cache::new(&cache), &mut Wdqs::new(None))?;
            println!("{n} Wikidata items in {}", cache.display());
        }
        "compile-wikidata" => {
            let out = path("--out", "solar-wikidata.hdc");
            let (g, st) = solar_wikidata::build(&cache)?;
            g.write(&out, &Source { dataset: "Wikidata", license: "CC0 1.0", url: "https://www.wikidata.org/", fetched: &dates(&cache), note: &format!("solar system subset, from {ENDPOINT}; each fact's item and statement ID is in the .edgecredits and .numbers sidecars") })?;
            report("Solar graph from Wikidata", &g, &out);
            println!("{st:?}");
        }
        "compile-usgs" => {
            let Some(kml) = opt.get("--kml") else { fail("--kml is needed") };
            let out = path("--out", "solar-usgs.hdc");
            let bodies = solar_usgs::parse_bodies(&fs::read_to_string(path("--bodies", "data/membrane/usgs-bodies.tsv"))?);
            let (g, st) = solar_usgs::build(Path::new(kml), &bodies)?;
            g.write(&out, &Source { dataset: "Gazetteer of Planetary Nomenclature (IAU, USGS, NASA)", license: "public domain", url: "https://planetarynames.wr.usgs.gov/", fetched: &format!("compiled {}", today()), note: "courtesy of the U.S. Geological Survey; each fact's own page is in the .edgecredits and .numbers sidecars" })?;
            report("Solar graph from the USGS gazetteer", &g, &out);
            println!("{st:?}");
        }
        other => fail(&format!("unknown command: {other}")),
    }
    Ok(())
}
