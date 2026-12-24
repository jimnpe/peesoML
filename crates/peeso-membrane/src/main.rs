//! `peeso-membrane`: the answer keys between peesoML's own sources, and the solar practice graph. Its own program, so `peeso-cli` is unchanged.

use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process;

use peeso_membrane::image::{Graph, Source};
use peeso_membrane::{check, fetch, fresh, keys_fetch, link_cmd, match_cmd, near, own, own_cmd, pack_cmd, sample, solar_usgs, solar_wikidata};
use wikidata::fetch::{Cache, ENDPOINT, Wdqs, today};
use wikidata::parse_roots;

const USAGE: &str = "usage:
  peeso-membrane conceptnet-links --dump conceptnet-assertions-5.7.0.csv.gz [--out conceptnet-links.tsv]
  peeso-membrane fetch-keys [--cache wikidata_cache]     (Wikidata's links to WordNet and the names of its items, into the cache wikidata-fetch started)
  peeso-membrane fetch-merged [--conceptnet-links conceptnet-links.tsv] [--cache wikidata_cache]   (which linked items Wikidata has merged since)
  peeso-membrane own-links --conceptnet <conceptnet.hdc> --dictionary-xml english-wordnet-2026.xml.gz --dictionary english.dict --almanac world.almanac --drives watch.observed.tsv
                 [--conceptnet-links conceptnet-links.tsv] [--cache wikidata_cache] [--pack packs/it-basics/facts.txt] [--out pairs] [--seed 20270501]
  peeso-membrane conceptnet-near --dump <dump> [--conceptnet-links conceptnet-links.tsv] [--out conceptnet-near.tsv]
  peeso-membrane match <own-links' options> [--conceptnet-near conceptnet-near.tsv] [--out matcher] [--seed 20270503]   (train, and choose on dev)
  peeso-membrane match-final <the same>   (scores the held-out half; works once)
  peeso-membrane pack-sheet <the same>    (what other sources have under the IT pack's names, for a person to mark)
  peeso-membrane fetch-fresh <the same> [--fresh-cache fresh_cache]   (Wikidata items peesoML doesn't have, to test on only)
  peeso-membrane match-fresh <the same> [--fresh-cache fresh_cache]   (does answering only with a shared name help? works once)
  peeso-membrane link-words <the same> [--links link-words.txt]   (ConceptNet words to link; then conceptnet-near with it as --conceptnet-links)
  peeso-membrane link <the same> [--more-near more-near.tsv] [--links links]   (all links, each tagged stated or inferred; nothing reads them)
practice graph:
  peeso-membrane fetch [--roots data/membrane/solar-roots.tsv] [--cache solar_cache]
  peeso-membrane compile-wikidata [--cache solar_cache] [--out solar-wikidata.hdc]
  peeso-membrane compile-usgs --kml <folder> [--bodies data/membrane/usgs-bodies.tsv] [--out solar-usgs.hdc]
  (both compile commands: [--sample 25 --seed <n>] prints random facts to read)";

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

/// Where peesoML's own sources are.
fn paths(opt: &BTreeMap<&str, &str>) -> own_cmd::Paths {
    let path = |flag: &str, default: &str| PathBuf::from(opt.get(flag).copied().unwrap_or(default));
    let need = |flag: &str| opt.get(flag).map_or_else(|| fail(&format!("{flag} is needed")), PathBuf::from);
    let mut names = need("--conceptnet").into_os_string();
    names.push(".names");
    own_cmd::Paths {
        conceptnet_links: path("--conceptnet-links", "conceptnet-links.tsv"),
        conceptnet_names: names.into(),
        dictionary_xml: need("--dictionary-xml"),
        dictionary: need("--dictionary"),
        wikidata_cache: path("--cache", "wikidata_cache"),
        almanac: need("--almanac"),
        pack: path("--pack", "packs/it-basics/facts.txt"),
        drives: need("--drives"),
        out: path("--out", "pairs"),
    }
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
    let seed: u64 = opt.get("--seed").copied().unwrap_or("20270501").parse().unwrap_or_else(|_| fail("--seed is a number"));
    let show = |g: &Graph| {
        if let Some(n) = opt.get("--sample") {
            println!("\n{}", sample::facts(g, &check::years(&cache), n.parse().unwrap_or(25), seed));
        }
    };
    match cmd.as_str() {
        "conceptnet-links" => {
            let Some(dump) = opt.get("--dump") else { fail("--dump is needed") };
            println!("{} links kept", own::conceptnet_links(Path::new(dump), &path("--out", "conceptnet-links.tsv"))?);
        }
        "conceptnet-near" => {
            let Some(dump) = opt.get("--dump") else { fail("--dump is needed") };
            println!("{} facts kept", near::collect(Path::new(dump), &path("--conceptnet-links", "conceptnet-links.tsv"), &path("--out", "conceptnet-near.tsv"))?);
        }
        "fetch-keys" => {
            let cache = Cache::new(&path("--cache", "wikidata_cache"));
            let mut ep = Wdqs::new(None);
            println!("{:?}, names of {} items", keys_fetch::wordnet_ids(&cache, &mut ep)?, keys_fetch::names(&cache, &mut ep)?);
        }
        "fetch-merged" => {
            let links = fs::read_to_string(path("--conceptnet-links", "conceptnet-links.tsv"))?;
            let items: std::collections::BTreeSet<String> = links.lines().map(|l| l.split('\t').collect::<Vec<_>>()).filter(|c| c.len() == 4 && c[1] == "wikidata").map(|c| c[2].to_string()).collect();
            keys_fetch::merged(&items.into_iter().collect::<Vec<_>>(), &Cache::new(&path("--cache", "wikidata_cache")), &mut Wdqs::new(None))?;
        }
        "own-links" => own_cmd::run(&paths(&opt), seed)?,
        "match" | "match-final" | "pack-sheet" | "fetch-fresh" | "match-fresh" | "link-words" | "link" => {
            let o = match_cmd::Opts {
                near: path("--conceptnet-near", "conceptnet-near.tsv"),
                out: path("--out", "matcher"),
                seed: opt.get("--seed").map_or(match_cmd::SEED, |_| seed),
                old_seed: 20270501,
                dump: opt.get("--dump-rows").map(PathBuf::from),
            };
            match cmd.as_str() {
                "match" => match_cmd::choose(&paths(&opt), &o)?,
                "match-final" => match_cmd::finish(&paths(&opt), &o)?,
                "fetch-fresh" => println!("{} items", fresh::fetch(&paths(&opt), &o, &Cache::new(&path("--fresh-cache", "fresh_cache")), &mut Wdqs::new(None))?),
                "match-fresh" => fresh::score(&paths(&opt), &o, &path("--fresh-cache", "fresh_cache"))?,
                "link-words" => println!("{} words", link_cmd::words(&paths(&opt), &path("--links", "link-words.txt"))?),
                "link" => link_cmd::run(&paths(&opt), &o, &path("--more-near", "more-near.tsv"), &path("--links", "links"))?,
                _ => println!("{} questions about the IT pack", pack_cmd::sheet(&paths(&opt), &o)?),
            }
        }
        "fetch" => {
            let roots = parse_roots(&fs::read_to_string(path("--roots", "data/membrane/solar-roots.tsv"))?);
            let n = fetch::fetch(&roots, &Cache::new(&cache), &mut Wdqs::new(None))?;
            // Operators and what they ran, to flag an operator that didn't exist yet.
            let (g, _) = solar_wikidata::build(&cache)?;
            let mut items: Vec<String> = g.edges.keys().filter(|e| e.2 == "OperatedBy").flat_map(|e| [e.0, e.1]).filter_map(|i| g.keys[i].rsplit('/').next()).map(str::to_string).collect();
            items.sort();
            items.dedup();
            keys_fetch::dates(&items, &Cache::new(&cache), &mut Wdqs::new(None))?;
            println!("{n} Wikidata items in {}", cache.display());
        }
        "compile-wikidata" => {
            let out = path("--out", "solar-wikidata.hdc");
            let (g, st) = solar_wikidata::build(&cache)?;
            g.write(&out, &Source { dataset: "Wikidata", license: "CC0 1.0", url: "https://www.wikidata.org/", fetched: &dates(&cache), note: &format!("solar system subset, from {ENDPOINT}; each fact's item and statement ID is in the .edgecredits and .numbers sidecars") })?;
            report("Solar graph from Wikidata", &g, &out);
            let years = check::years(&cache);
            let (dated, all) = check::checkable(&g, &years);
            println!("{st:?}\n{} operators began after what they ran; {dated} of {all} operator links have both dates", check::too_early(&g, &years).len());
            show(&g);
        }
        "compile-usgs" => {
            let Some(kml) = opt.get("--kml") else { fail("--kml is needed") };
            let out = path("--out", "solar-usgs.hdc");
            let bodies = solar_usgs::parse_bodies(&fs::read_to_string(path("--bodies", "data/membrane/usgs-bodies.tsv"))?);
            let (g, st) = solar_usgs::build(Path::new(kml), &bodies)?;
            g.write(&out, &Source { dataset: "Gazetteer of Planetary Nomenclature (IAU, USGS, NASA)", license: "public domain", url: "https://planetarynames.wr.usgs.gov/", fetched: &format!("compiled {}", today()), note: "courtesy of the U.S. Geological Survey; each fact's own page is in the .edgecredits and .numbers sidecars" })?;
            report("Solar graph from the USGS gazetteer", &g, &out);
            println!("{st:?}");
            show(&g);
        }
        other => fail(&format!("unknown command: {other}")),
    }
    Ok(())
}
