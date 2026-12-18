//! `wonder anticheat-fetch` and `wonder anticheat-score`: the two steps `anti_cheat/run.py`
//! needs from the binary. Neither writes to a training data directory or to any model file.

use std::io;
use std::path::PathBuf;
use std::process;

use wonder::encode::memory::{ConceptMemory, DEFAULT_FUZZY_THRESHOLD};
use wonder::fetch::manifest::Manifest;
use wonder::fetch::source::{BookSource, DEFAULT_MIN_INTERVAL, DEFAULT_MIRROR, DEFAULT_USER_AGENT, HttpClient, HttpMirror, LocalMirror};
use wonder::fetch::{DataPaths, FetchConfig, ensure_catalogs, fetch_pool_books, load_eligible};
use wonder::sequence::score::{load_trained, score_items, train_fresh};
use wonder::sequence::train::LearnOptions;

use crate::{parse_num, print_usage, value};

fn unknown(flag: &str) -> ! {
    eprintln!("Unknown option: {flag}");
    print_usage();
    process::exit(2);
}

/// Fetches pool books, in the order given, into a separate (temporary) data directory.
pub fn run_fetch(args: &[String]) -> io::Result<()> {
    let mut data_dir: Option<PathBuf> = None;
    let mut ids: Vec<u32> = Vec::new();
    let mut want = 5usize;
    let mut mirror = DEFAULT_MIRROR.to_string();
    let mut local_mirror: Option<PathBuf> = None;
    let mut i = 0;
    while i < args.len() {
        let flag = args[i].as_str();
        let v = value(args, i, flag);
        match flag {
            "--data-dir" => data_dir = Some(PathBuf::from(v)),
            "--ids" => ids = v.split(',').filter(|s| !s.is_empty()).map(|s| parse_num(s, flag)).collect(),
            "--want" => want = parse_num(v, flag),
            "--mirror" => mirror = v.to_string(),
            "--local-mirror" => local_mirror = Some(PathBuf::from(v)),
            other => unknown(other),
        }
        i += 2;
    }
    let Some(data_dir) = data_dir else {
        eprintln!("anticheat-fetch needs --data-dir (a scratch directory, never the training one)");
        process::exit(2);
    };
    let paths = DataPaths::new(&data_dir);
    let mut client = HttpClient::new(DEFAULT_USER_AGENT, DEFAULT_MIN_INTERVAL);
    ensure_catalogs(&paths, &mut client, false)?;
    let entries = load_eligible(&paths)?;
    let mut manifest = Manifest::open(&paths.manifest)?;
    let mut source: Box<dyn BookSource> = match local_mirror {
        Some(root) => Box::new(LocalMirror { root }),
        None => Box::new(HttpMirror { base_url: mirror, client }),
    };
    let stats = fetch_pool_books(&ids, want, &entries, &paths, &mut manifest, source.as_mut(), &FetchConfig::default())?;
    println!(
        "fetched={} missing={} rejected={} failed={}",
        stats.fetched, stats.missing, stats.rejected, stats.failed
    );
    Ok(())
}

/// Prints one JSON line per test paragraph: the model's and the baselines' predictions.
pub fn run_score(args: &[String]) -> io::Result<()> {
    let mut images: Vec<PathBuf> = Vec::new();
    let mut model_data: Option<PathBuf> = None;
    let mut train_encoded: Option<PathBuf> = None;
    let mut test_encoded: Option<PathBuf> = None;
    let mut opts = LearnOptions::default();
    let mut seed = 0u64;
    let mut i = 0;
    while i < args.len() {
        let flag = args[i].as_str();
        let v = value(args, i, flag);
        match flag {
            "--concepts" => images.push(PathBuf::from(v)),
            "--model-data" => model_data = Some(PathBuf::from(v)),
            "--train-encoded" => train_encoded = Some(PathBuf::from(v)),
            "--test-encoded" => test_encoded = Some(PathBuf::from(v)),
            "--seed" => seed = parse_num(v, flag),
            "--top-k" => opts.top_k = parse_num(v, flag),
            "--context" => opts.context_len = parse_num(v, flag),
            "--held-out-percent" => opts.held_out_percent = parse_num(v, flag),
            "--learn-seed" => opts.seed = parse_num(v, flag),
            other => unknown(other),
        }
        i += 2;
    }
    let Some(test) = test_encoded else {
        eprintln!("anticheat-score needs --test-encoded");
        process::exit(2);
    };
    if images.is_empty() || opts.top_k == 0 || opts.context_len == 0 {
        eprintln!("anticheat-score needs --concepts, and --top-k/--context above 0");
        process::exit(2);
    }
    let refs: Vec<&std::path::Path> = images.iter().map(PathBuf::as_path).collect();
    let concepts = ConceptMemory::open(&refs, DEFAULT_FUZZY_THRESHOLD)?;
    let model = match (model_data, train_encoded) {
        (Some(data), None) => load_trained(&data, &opts)?,
        (None, Some(dir)) => train_fresh(&concepts, &dir, opts.context_len)?,
        _ => {
            eprintln!("anticheat-score needs exactly one of --model-data or --train-encoded");
            process::exit(2);
        }
    };
    print!("{}", score_items(&concepts, &model, &test, opts.top_k, seed)?);
    Ok(())
}
