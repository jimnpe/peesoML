use std::collections::HashMap;
use std::env;
use std::io;
use std::path::PathBuf;
use std::process;
use std::time::Duration;

use wonder::fetch::manifest::{BookStatus, Manifest};
use wonder::fetch::source::{
    BookSource, DEFAULT_MIN_INTERVAL, DEFAULT_MIRROR, DEFAULT_USER_AGENT, HttpClient, HttpMirror, LocalMirror,
};
use wonder::encode::memory::{ConceptMemory, DEFAULT_FUZZY_THRESHOLD, VectorKind};
use wonder::eval::report::{EvalOptions, Family, compare, format_report};
use storage_mmap::Relation;
use wonder::encode::encode_preview;
use wonder::encode_pending;
use wonder::relate::{format_what, format_why, load_names, load_sources, what, why};
use wonder::fetch::{DataPaths, FetchConfig, ensure_catalogs, fetch_books, load_eligible};

fn print_usage() {
    eprintln!("Usage:");
    eprintln!("  wonder fetch [--data-dir wonder_data] [--limit 50] [--seed N]");
    eprintln!("               [--mirror https://gutenberg.pglaf.org/ | --local-mirror <rsync dir>]");
    eprintln!("               [--user-agent <text>] [--interval-secs 2] [--refresh-catalog] [--nonfiction]");
    eprintln!("  wonder encode [--data-dir wonder_data] [--concepts base.hdc]... [--fuzzy-threshold 0.70] [--limit N]");
    eprintln!("                [--preview-into <dir>]   (encode into <dir>, keep text and manifest as they are; for comparisons)");
    eprintln!("  wonder eval [--data-dir wonder_data] --family name=atomic,concepts=cn.hdc[,indexed=cn.indexed.hdc][,encoded=dir]...");
    eprintln!("              [--per-book 40] [--held-out-percent 50] [--seed N]");
    eprintln!("  wonder why <concept> [--concepts conceptnet.hdc] [--hops 2]");
    eprintln!("  wonder what <concept> <Relation> [--concepts conceptnet.hdc]   e.g. wonder what fire Causes");
}

fn value<'a>(args: &'a [String], i: usize, flag: &str) -> &'a str {
    args.get(i + 1).map(String::as_str).unwrap_or_else(|| {
        eprintln!("{flag} needs a value");
        process::exit(2);
    })
}

fn parse_num<T: std::str::FromStr>(raw: &str, flag: &str) -> T {
    raw.parse().unwrap_or_else(|_| {
        eprintln!("{flag}: not a number: {raw}");
        process::exit(2);
    })
}

fn run_fetch(args: &[String]) -> io::Result<()> {
    let mut data_dir = PathBuf::from("wonder_data");
    let mut cfg = FetchConfig::default();
    let mut mirror = DEFAULT_MIRROR.to_string();
    let mut local_mirror: Option<PathBuf> = None;
    let mut user_agent = DEFAULT_USER_AGENT.to_string();
    let mut interval = DEFAULT_MIN_INTERVAL;
    let mut refresh = false;
    let mut nonfiction = false;
    let mut i = 0;
    while i < args.len() {
        let flag = args[i].as_str();
        match flag {
            "--refresh-catalog" | "--nonfiction" => {
                refresh |= flag == "--refresh-catalog";
                nonfiction |= flag == "--nonfiction";
                i += 1;
                continue;
            }
            "--data-dir" => data_dir = PathBuf::from(value(args, i, flag)),
            "--limit" => cfg.limit = parse_num(value(args, i, flag), flag),
            "--seed" => cfg.seed = parse_num(value(args, i, flag), flag),
            "--mirror" => mirror = value(args, i, flag).to_string(),
            "--local-mirror" => local_mirror = Some(PathBuf::from(value(args, i, flag))),
            "--user-agent" => user_agent = value(args, i, flag).to_string(),
            "--interval-secs" => {
                // Never faster than one request per second, whatever is asked.
                let secs: f64 = parse_num(value(args, i, flag), flag);
                interval = Duration::from_secs_f64(secs.max(1.0));
            }
            other => {
                eprintln!("Unknown option: {other}");
                print_usage();
                process::exit(2);
            }
        }
        i += 2;
    }

    let paths = DataPaths::new(&data_dir);
    let mut client = HttpClient::new(&user_agent, interval);
    ensure_catalogs(&paths, &mut client, refresh)?;
    let mut entries = load_eligible(&paths)?;
    if nonfiction {
        entries.retain(|e| e.is_nonfiction());
    }
    let mut manifest = Manifest::open(&paths.manifest)?;
    let mut source: Box<dyn BookSource> = match local_mirror {
        Some(root) => Box::new(LocalMirror { root }),
        None => Box::new(HttpMirror { base_url: mirror, client }),
    };
    let stats = fetch_books(&entries, &paths, &mut manifest, source.as_mut(), &cfg, || false)?;
    println!(
        "eligible={} already_done={} fetched={} missing={} rejected={} failed={} (manifest: {} fetched, {} encoded)",
        stats.eligible,
        stats.already_done,
        stats.fetched,
        stats.missing,
        stats.rejected,
        stats.failed,
        manifest.count(BookStatus::Fetched),
        manifest.count(BookStatus::Encoded),
    );
    Ok(())
}

fn run_encode(args: &[String]) -> io::Result<()> {
    let mut data_dir = PathBuf::from("wonder_data");
    let mut images: Vec<PathBuf> = Vec::new();
    let mut threshold = DEFAULT_FUZZY_THRESHOLD;
    let mut limit = usize::MAX;
    let mut preview: Option<PathBuf> = None;
    let mut i = 0;
    while i < args.len() {
        let flag = args[i].as_str();
        match flag {
            "--data-dir" => data_dir = PathBuf::from(value(args, i, flag)),
            "--concepts" => images.push(PathBuf::from(value(args, i, flag))),
            "--fuzzy-threshold" => threshold = parse_num(value(args, i, flag), flag),
            "--limit" => limit = parse_num(value(args, i, flag), flag),
            "--preview-into" => preview = Some(PathBuf::from(value(args, i, flag))),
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
    let image_refs: Vec<&std::path::Path> = images.iter().map(PathBuf::as_path).collect();
    let mut memory = ConceptMemory::open(&image_refs, threshold)?;
    let paths = DataPaths::new(&data_dir);
    let mut manifest = Manifest::open(&paths.manifest)?;
    let stats = match &preview {
        Some(dir) => encode_preview(&paths, &manifest, &mut memory, dir)?,
        None => encode_pending(&paths, &mut manifest, &mut memory, limit, || false)?,
    };
    println!(
        "concepts={} books={} paragraphs={} without_concepts={} concept_mentions={} (manifest: {} encoded, {} waiting)",
        memory.len(),
        stats.books,
        stats.paragraphs,
        stats.paragraphs_without_concepts,
        stats.concept_mentions,
        manifest.count(BookStatus::Encoded),
        manifest.count(BookStatus::Fetched),
    );
    Ok(())
}

/// `--family name=..,concepts=..[,indexed=..][,encoded=..]`, repeatable.
fn run_eval(args: &[String]) -> io::Result<()> {
    let mut data_dir = PathBuf::from("wonder_data");
    let mut specs: Vec<HashMap<String, String>> = Vec::new();
    let mut opts = EvalOptions::default();
    let mut i = 0;
    while i < args.len() {
        let flag = args[i].as_str();
        let v = value(args, i, flag);
        match flag {
            "--data-dir" => data_dir = PathBuf::from(v),
            "--family" => specs.push(
                v.split(',').filter_map(|kv| kv.split_once('=')).map(|(k, v)| (k.trim().to_string(), v.trim().to_string())).collect(),
            ),
            "--per-book" => opts.per_book = parse_num(v, flag),
            "--held-out-percent" => opts.held_out_percent = parse_num(v, flag),
            "--seed" => opts.seed = parse_num(v, flag),
            other => {
                eprintln!("Unknown option: {other}");
                print_usage();
                process::exit(2);
            }
        }
        i += 2;
    }
    let paths = DataPaths::new(&data_dir);
    let mut loaded = Vec::new();
    for spec in &specs {
        let Some(concepts) = spec.get("concepts") else {
            eprintln!("--family needs concepts=<image.hdc>");
            process::exit(2);
        };
        let mut memory = ConceptMemory::open(&[std::path::Path::new(concepts)], DEFAULT_FUZZY_THRESHOLD)?;
        let kind = match spec.get("indexed") {
            Some(ix) => {
                memory.attach_indexed(&[std::path::Path::new(ix)])?;
                VectorKind::Indexed
            }
            None => VectorKind::Atomic,
        };
        let encoded = spec.get("encoded").map_or_else(|| paths.encoded_dir.clone(), PathBuf::from);
        loaded.push((spec.get("name").cloned().unwrap_or_else(|| concepts.clone()), memory, kind, encoded));
    }
    let families: Vec<Family<'_>> = loaded
        .iter()
        .map(|(label, memory, kind, dir)| Family { label: label.clone(), memory, kind: *kind, encoded_dir: dir })
        .collect();
    let report = format_report(&compare(&families, &opts)?);
    std::fs::write(paths.root.join("eval_report.md"), &report)?;
    print!("{report}");
    Ok(())
}

/// `wonder why <concept>` and `wonder what <concept> <Relation>`.
fn run_relate(command: &str, args: &[String]) -> io::Result<()> {
    let mut images: Vec<PathBuf> = Vec::new();
    let mut hops = 2usize;
    let mut words: Vec<&str> = Vec::new();
    let mut i = 0;
    while i < args.len() {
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

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    let result = match args.first().map(String::as_str) {
        Some("fetch") => run_fetch(&args[1..]),
        Some("encode") => run_encode(&args[1..]),
        Some("eval") => run_eval(&args[1..]),
        Some(cmd @ ("why" | "what")) => run_relate(cmd, &args[1..]),
        _ => {
            print_usage();
            process::exit(2);
        }
    };
    if let Err(e) = result {
        eprintln!("wonder: {e}");
        process::exit(1);
    }
}
