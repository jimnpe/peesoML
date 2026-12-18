//! `wonder flyhash-bench words|vectors`: the FlyHash experiment's dev and test runs.
//! Prints tables only; writes nothing but the stored projection and index (with `--store`).

use std::io;
use std::path::{Path, PathBuf};
use std::process;

use wonder::encode::memory::{ConceptMemory, DEFAULT_FUZZY_THRESHOLD};
use wonder::flyhash::config::{FlyConfig, FlyFile};
use wonder::flyhash::{bench_vectors as bv, bench_words as bw};
use wonder::sequence::evaluate::Cleanup;
use wonder::sequence::train::LearnOptions;
use wonder::sequence::{open_concepts, peak_rss_mb};

use crate::{parse_num, print_usage, value};

struct Args {
    images: Vec<PathBuf>,
    data_dir: PathBuf,
    config: Option<PathBuf>,
    grid: bool,
    n: usize,
    seed: u64,
    split: String,
    budget_mb: f64,
    max_items: usize,
    store: Option<PathBuf>,
}

fn parse(args: &[String]) -> Args {
    let mut a = Args {
        images: Vec::new(), data_dir: PathBuf::from("wonder_data"), config: None, grid: false, n: 2500,
        seed: 0xF1D_E000, split: "dev".into(), budget_mb: 1024.0, max_items: 60_000, store: None,
    };
    let mut i = 0;
    while i < args.len() {
        let flag = args[i].as_str();
        if flag == "--grid" {
            a.grid = true;
            i += 1;
            continue;
        }
        let v = value(args, i, flag);
        match flag {
            "--concepts" => a.images.push(PathBuf::from(v)),
            "--data-dir" => a.data_dir = PathBuf::from(v),
            "--config" => a.config = Some(PathBuf::from(v)),
            "--words" | "--queries" => a.n = parse_num(v, flag),
            "--seed" => a.seed = parse_num(v, flag),
            "--split" => a.split = v.to_string(),
            "--budget-mb" => a.budget_mb = parse_num(v, flag),
            "--max-items" => a.max_items = parse_num(v, flag),
            "--store" => a.store = Some(PathBuf::from(v)),
            other => {
                eprintln!("Unknown option: {other}");
                print_usage();
                process::exit(2);
            }
        }
        i += 2;
    }
    if a.images.is_empty() {
        a.images.push(PathBuf::from("base.hdc"));
    }
    a
}

pub fn run(args: &[String]) -> io::Result<()> {
    match args.first().map(String::as_str) {
        Some("words") => words(&parse(&args[1..])),
        Some("vectors") => vectors(&parse(&args[1..])),
        _ => {
            print_usage();
            process::exit(2);
        }
    }
}

fn words(a: &Args) -> io::Result<()> {
    let refs: Vec<&Path> = a.images.iter().map(PathBuf::as_path).collect();
    let memory = ConceptMemory::open(&refs, DEFAULT_FUZZY_THRESHOLD)?;
    let vocab = memory.vocab();
    let base = FlyFile::load(a.config.as_deref())?;
    let mut setups = vec![base.clone()];
    if a.grid {
        for expansion in [10, 20, 40] {
            for active_percent in [2.0, 5.0, 10.0] {
                for inputs in [3, 6] {
                    for word_inputs in [256, 1024] {
                        let words = FlyConfig { expansion, active_percent, inputs, ..base.words };
                        let f = FlyFile { words, word_inputs, ..base.clone() };
                        if f != base {
                            setups.push(f);
                        }
                    }
                }
            }
        }
    }
    let dev = bw::dev_words(vocab.keys(), a.n, a.seed);
    println!("Part A dev set: {} words (seed {}), vocabulary {} words, threshold {}.", dev.len(), a.seed, vocab.len(), memory.fuzzy_threshold());
    let rows = bw::compare(vocab, &dev, memory.fuzzy_threshold(), !memory.is_legacy(), &setups);
    print!("{}", bw::format_rows(&rows));
    println!("Peak memory {:.0} MB.", peak_rss_mb());
    Ok(())
}

fn vectors(a: &Args) -> io::Result<()> {
    let memory = open_concepts(&a.images)?;
    let encoded = a.data_dir.join("encoded");
    let split = bv::split(&encoded, &LearnOptions::default())?;
    let query_books = if a.split == "held" { &split.held } else { &split.dev };
    let base = FlyFile::load(a.config.as_deref())?;
    let mut setups: Vec<(FlyConfig, Vec<usize>)> = vec![(base.vectors, vec![base.vector_shortlist])];
    if a.grid {
        setups.clear();
        for expansion in [20, 10, 5, 2] {
            for active_percent in [5.0, 2.0, 1.0, 0.5] {
                setups.push((FlyConfig { expansion, active_percent, ..base.vectors }, vec![50, 200, 1000]));
            }
        }
    }
    let queries = bv::paragraph_vectors(&memory, &split.idf, &encoded, query_books, a.n)?;
    println!(
        "Part B on {} queries from the {} books {:?} ({} training books for items).",
        queries.len(), a.split, query_books, split.fit.len()
    );
    let cleanup = Cleanup::new(&memory, split.idf.document_frequencies().map(|(id, _)| id).collect());
    let concept_items: Vec<&hdc_math::HyperVector10k> = cleanup.items.iter().map(|x| x.1).collect();
    let store = |name: &str| a.store.as_ref().map(|d| d.join(format!("{name}.flyidx")));
    if let Some(d) = &a.store {
        std::fs::create_dir_all(d)?;
    }
    let rows = bv::bench(&concept_items, &queries, &setups, 10, a.budget_mb, store("cleanup").as_deref())?;
    print!("{}", bv::format_rows("Concept cleanup (paragraph vector -> 10 nearest concept vectors):", &rows));
    drop(concept_items);
    let paragraphs = bv::paragraph_vectors(&memory, &split.idf, &encoded, &split.fit, a.max_items)?;
    let items: Vec<&hdc_math::HyperVector10k> = paragraphs.iter().collect();
    let rows = bv::bench(&items, &queries, &setups, 10, a.budget_mb, store("paragraphs").as_deref())?;
    print!("{}", bv::format_rows("Paragraph neighbours (paragraph vector -> 10 nearest training paragraphs):", &rows));
    println!("Peak memory {:.0} MB.", peak_rss_mb());
    Ok(())
}
