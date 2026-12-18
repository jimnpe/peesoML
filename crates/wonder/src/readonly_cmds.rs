//! `wonder inspect-matching`, `wonder why` and `wonder what`: read-only commands.

use std::collections::HashMap;
use std::io;
use std::path::PathBuf;
use std::process;

use storage_mmap::Relation;
use wonder::encode::memory::{ConceptMemory, DEFAULT_FUZZY_THRESHOLD};
use wonder::eval::report::EvalOptions;
use wonder::fetch::manifest::Manifest;
use wonder::fetch::source::{BookSource, DEFAULT_MIN_INTERVAL, DEFAULT_MIRROR, DEFAULT_USER_AGENT, HttpClient, HttpMirror, LocalMirror};
use wonder::fetch::{DataPaths, FetchConfig};
use wonder::relate::{format_what, format_why, load_names, load_sources, what, why};

use crate::{parse_num, print_usage, value};

pub fn run_inspect(args: &[String]) -> io::Result<()> {
    let mut data_dir = PathBuf::from("wonder_data");
    let mut images: Vec<PathBuf> = Vec::new();
    let mut count = 20usize;
    let mut held_out_percent = EvalOptions::default().held_out_percent;
    let mut split_seed = EvalOptions::default().seed;
    let mut seed = 0x1D5Eu64;
    let mut mirror = DEFAULT_MIRROR.to_string();
    let mut local_mirror: Option<PathBuf> = None;
    let mut tsv: Option<PathBuf> = None;
    let mut fly = FlySwitch::default();
    let mut i = 0;
    while i < args.len() {
        let flag = args[i].as_str();
        if flag == "--flyhash" {
            fly.on = true;
            i += 1;
            continue;
        }
        let v = value(args, i, flag);
        if fly.take(flag, v) {
            i += 2;
            continue;
        }
        match flag {
            "--data-dir" => data_dir = PathBuf::from(v),
            "--concepts" => images.push(PathBuf::from(v)),
            "--count" => count = parse_num(v, flag),
            "--held-out-percent" => held_out_percent = parse_num(v, flag),
            "--split-seed" => split_seed = parse_num(v, flag),
            "--seed" => seed = parse_num(v, flag),
            "--mirror" => mirror = v.to_string(),
            "--local-mirror" => local_mirror = Some(PathBuf::from(v)),
            "--matches-tsv" => tsv = Some(PathBuf::from(v)),
            other => {
                eprintln!("Unknown option: {other}");
                print_usage();
                process::exit(2);
            }
        }
        i += 2;
    }
    if images.is_empty() {
        images.push(PathBuf::from("base.hdc"));
    }
    let refs: Vec<&std::path::Path> = images.iter().map(PathBuf::as_path).collect();
    let mut memory = ConceptMemory::open(&refs, DEFAULT_FUZZY_THRESHOLD)?;
    if fly.on {
        // "after" in the report and the TSV is then the FlyHash matcher.
        fly.enable(&mut memory)?;
    }
    let mut legacy = ConceptMemory::open_legacy(&refs)?;
    let paths = DataPaths::new(&data_dir);
    let manifest = Manifest::open(&paths.manifest)?;
    let titles: HashMap<u32, String> = manifest.records().map(|r| (r.id, r.title.clone())).collect();
    let held_out: Vec<u32> = wonder::eval::report::encoded_ids(&paths.encoded_dir)?
        .into_iter()
        .filter(|&id| wonder::eval::is_held_out(id, split_seed, held_out_percent))
        .collect();
    let mut source: Box<dyn BookSource> = match local_mirror {
        Some(root) => Box::new(LocalMirror { root }),
        None => Box::new(HttpMirror {
            base_url: mirror,
            client: HttpClient::new(DEFAULT_USER_AGENT, DEFAULT_MIN_INTERVAL),
        }),
    };
    let items = wonder::inspect::inspect(
        &held_out,
        source.as_mut(),
        &mut legacy,
        &mut memory,
        count,
        seed,
        FetchConfig::default().min_words,
    )?;
    print!("{}", wonder::inspect::format_inspection(&items, &memory, &titles));
    if let Some(path) = tsv {
        std::fs::write(path, wonder::inspect::matches_tsv(&items, &memory))?;
    }
    if fly.on {
        // Fresh memories so both start from a cold fuzzy cache.
        let texts: Vec<&str> = items.iter().map(|x| x.text.as_str()).collect();
        let old = wonder::flyhash::check::run(&mut ConceptMemory::open(&refs, DEFAULT_FUZZY_THRESHOLD)?, &texts);
        let mut flymem = ConceptMemory::open(&refs, DEFAULT_FUZZY_THRESHOLD)?;
        fly.enable(&mut flymem)?;
        let new = wonder::flyhash::check::run(&mut flymem, &texts);
        print!("{}", wonder::flyhash::check::format(&old, &new));
        println!("Peak memory {:.0} MB.", wonder::sequence::peak_rss_mb());
    }
    Ok(())
}

/// `--flyhash [--flyhash-config FILE] [--flyhash-dir DIR]`: FlyHash candidates for fuzzy matching.
#[derive(Default)]
pub struct FlySwitch {
    pub on: bool,
    pub config: Option<PathBuf>,
    pub dir: Option<PathBuf>,
}

impl FlySwitch {
    pub fn take(&mut self, flag: &str, v: &str) -> bool {
        match flag {
            "--flyhash-config" => self.config = Some(PathBuf::from(v)),
            "--flyhash-dir" => self.dir = Some(PathBuf::from(v)),
            _ => return false,
        }
        true
    }

    pub fn enable(&self, memory: &mut ConceptMemory) -> io::Result<()> {
        let file = wonder::flyhash::config::FlyFile::load(self.config.as_deref())?;
        memory.enable_flyhash(&file, self.dir.as_deref())
    }
}

/// `wonder why <concept>` and `wonder what <concept> <Relation>`.
pub fn run_relate(command: &str, args: &[String]) -> io::Result<()> {
    let mut images: Vec<PathBuf> = Vec::new();
    let mut hops = 2usize;
    let mut words: Vec<&str> = Vec::new();
    let mut fly = FlySwitch::default();
    let mut i = 0;
    while i < args.len() {
        if args[i] == "--flyhash" {
            fly.on = true;
            i += 1;
            continue;
        }
        if args.get(i + 1).is_some() && fly.take(&args[i], &args[i + 1]) {
            i += 2;
            continue;
        }
        match args[i].as_str() {
            "--concepts" => images.push(PathBuf::from(value(args, i, "--concepts"))),
            "--hops" => hops = parse_num(value(args, i, "--hops"), "--hops"),
            word => {
                words.push(word);
                i += 1;
                continue;
            }
        }
        i += 2;
    }
    if images.is_empty() {
        images.push(PathBuf::from("base.hdc"));
    }
    let relation = if command == "what" {
        let last = words.pop().unwrap_or_default();
        Some(Relation::from_name(last).unwrap_or_else(|| {
            eprintln!("Unknown relation: {last}");
            process::exit(2);
        }))
    } else {
        None
    };
    let phrase = words.join(" ").to_lowercase();
    let refs: Vec<&std::path::Path> = images.iter().map(PathBuf::as_path).collect();
    let mut memory = ConceptMemory::open(&refs, DEFAULT_FUZZY_THRESHOLD)?;
    if fly.on {
        fly.enable(&mut memory)?;
    }
    let Some(concept) = memory.exact(&phrase).or_else(|| memory.fuzzy(&phrase)) else {
        println!("\"{phrase}\" is not a concept in the base graph.");
        return Ok(());
    };
    let (sources, names) = (load_sources(&refs), load_names(&refs)?);
    match relation {
        Some(r) => print!("{}", format_what(&names, concept, r, &what(&memory, concept, r, &sources))),
        None => print!("{}", format_why(&names, concept, &why(&memory, concept, hops, 5, &sources))),
    }
    Ok(())
}
