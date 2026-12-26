use std::env;
use std::io::{self, BufRead, Write};
use std::path::PathBuf;
use std::process;
use codec_lang::semantic::IndexingConfig;
use storage_mmap::Relation;
use peeso_cli::{index_concepts, indexed_path, ConceptNetOptions, Feedback, PeesoSession, compile_base, compile_conceptnet, compile_lod};
const DEFAULT_SEED: &str = "data/common_sense_seed.toml";
fn print_usage() {
    eprintln!("Usage:\n  peeso-cli compile-base [--seed <toml>] [--out <base.hdc>]\n  peeso-cli compile-lod --catalog <lod-data.json> --rdf-dir <dir> --out <lod_base.hdc> [--max-nodes <N>]");
    eprintln!("  peeso-cli compile-conceptnet --input <assertions.csv[.gz]> --out <conceptnet.hdc> [--lang en] [--min-weight 1.5] [--max-nodes 250000]");
    eprintln!("    (also writes <out>.indexed.hdc; --index-rounds 2 --index-self-weight 1 --index-neighbour-weight 1, rounds 0 = skip;\n     --index-relation-weight IsA=1.0 ... per relation; --exclude-relation AtLocation drops a relation)");
    eprintln!("  peeso-cli index-concepts --input <image.hdc> [--out <image.indexed.hdc>] [--index-rounds ...]\n  peeso-cli teach --base <base.hdc> --personal <personal.hdc> \"<cause> -> <action>: <explanation>\"");
    eprintln!("  peeso-cli run (legacy: SNN tiers, retired for answering 2026-12-19; use chat) --base <base.hdc> [--lod <image.hdc>]... --personal <personal.hdc> [--seed <toml>] [--trace]");
    eprintln!("  peeso-cli chat|answer-dev [--concepts conceptnet.hdc]... [--lod lod_base.hdc]... [--seed data/common_sense_seed.toml] [--personal personal.hdc] [--templates data/answer.lang] [--dev data/answer_dev.tsv] [--plain P --ratio R --seed-match S --recall-threshold T] [--no-senses] [--wikidata wikidata.hdc] [--online online.hdc] [--search (chat: on \"I don't know\", look the concept up on Wikipedia and ArchWiki)] [--pack <pack.hdc>]... [--inherit] [--fairness-dir data/fairness --usage <usage.tsv[.gz]> --groups <groups.tsv> --reviewed fairness.reviewed.tsv | --no-fairness] [--converse on|off (or PEESO_CONVERSE=1; off by default) --converse-model <dir>] [--accounts accounts.json --account <name> --device <name> (content settings)]");
    eprintln!("  peeso-cli memory list | search <text> | show <id> | edit <id> <field>=<value> | delete <id>  [--personal personal.hdc]\n  peeso-cli sense-ranks --wordnet <WordNet 3.0 dict dir> --out <conceptnet.hdc>.senseranks\n{}\n{}\n{}\n{}\n{}\n{}\n{}\n{}\n{}\n{}\n{}\n{}\n{}\n{}", dictionary_cmd::USAGE, chat::USAGE, wikidata_cmd::USAGE, online_cmd::USAGE, pack_cmd::USAGE, watch_cmd::USAGE, audit_cmd::USAGE, fairness_cmd::USAGE, setup_cmd::USAGE, account_cmd::USAGE, guess_cmd::USAGE, near_cmd::USAGE, conflicts_cmd::USAGE, maintenance_cmd::USAGE);
}
mod account_cmd;
mod audit_cmd;
mod chat;
mod dictionary_cmd;
mod fairness_cmd;
mod guess_cmd;
mod conflicts_cmd;
mod maintenance_cmd;
mod near_cmd;
mod online_cmd;
mod pack_cmd;
mod setup_cmd;
mod watch_cmd;
mod wikidata_cmd;

fn run_compile(args: &[String]) -> io::Result<()> {
    let mut seed = PathBuf::from(DEFAULT_SEED);
    let mut out = PathBuf::from("base.hdc");
    let (mut positional, mut i) = (Vec::new(), 0);
    while i < args.len() {
        match args[i].as_str() {
            "--seed" if i + 1 < args.len() => {
                seed = PathBuf::from(&args[i + 1]);
                i += 2;
            }
            "--out" if i + 1 < args.len() => {
                out = PathBuf::from(&args[i + 1]);
                i += 2;
            }
            val if !val.starts_with("--") => {
                positional.push(val);
                i += 1;
            }
            other => {
                eprintln!("Unknown option: {other}");
                process::exit(2);
            }
        }
    }
    if let Some(p0) = positional.first() {
        seed = PathBuf::from(p0);
    }
    if let Some(p1) = positional.get(1) {
        out = PathBuf::from(p1);
    }
    let count = compile_base(&seed, &out)?;
    println!("Compiled {count} seed triples -> {}", out.display());
    Ok(())
}

fn run_compile_lod(args: &[String]) -> io::Result<()> {
    let mut catalog = PathBuf::from("lod-data.json");
    let mut rdf_dir = PathBuf::from("./rdf_dumps");
    let mut out = PathBuf::from("lod_base.hdc");
    let (mut max_nodes, mut i): (usize, usize) = (1_000_000, 0);
    while i < args.len() {
        match args[i].as_str() {
            "--catalog" if i + 1 < args.len() => {
                catalog = PathBuf::from(&args[i + 1]);
                i += 2;
            }
            "--rdf-dir" if i + 1 < args.len() => {
                rdf_dir = PathBuf::from(&args[i + 1]);
                i += 2;
            }
            "--out" if i + 1 < args.len() => {
                out = PathBuf::from(&args[i + 1]);
                i += 2;
            }
            "--max-nodes" if i + 1 < args.len() => {
                max_nodes = args[i + 1].parse().unwrap_or_else(|_| {
                    eprintln!("Invalid --max-nodes value: {}", args[i + 1]);
                    process::exit(2);
                });
                i += 2;
            }
            other => {
                eprintln!("Unknown option: {other}");
                process::exit(2);
            }
        }
    }

    let stats = compile_lod(&catalog, &rdf_dir, &out, max_nodes)?;
    println!("Compiled LOD: {} datasets loaded ({} filtered) -> {} nodes, {} edges -> {}", stats.datasets_loaded, stats.datasets_filtered, stats.nodes, stats.edges, out.display());
    Ok(())
}

fn parse_or_exit<T: std::str::FromStr>(flag: &str, raw: &str) -> T {
    raw.parse().unwrap_or_else(|_| {
        eprintln!("Invalid {flag} value: {raw}");
        process::exit(2);
    })
}

fn run_compile_conceptnet(args: &[String]) -> io::Result<()> {
    let mut input = PathBuf::from("data/conceptnet/conceptnet-assertions-5.7.0.csv.gz");
    let mut out = PathBuf::from("conceptnet.hdc");
    let mut opts = ConceptNetOptions::default();
    let mut cfg = IndexingConfig::default();
    let mut indexed_out: Option<PathBuf> = None;
    let index_only = args.first().is_some_and(|a| a == "index-concepts");
    let args = &args[1..];
    let mut i = 0;
    while i + 1 < args.len() {
        let val = &args[i + 1];
        match args[i].as_str() {
            "--input" => input = PathBuf::from(val),
            "--out" if index_only => indexed_out = Some(PathBuf::from(val)),
            "--out" => out = PathBuf::from(val),
            "--index-rounds" => cfg.rounds = parse_or_exit("--index-rounds", val),
            "--index-self-weight" => cfg.self_weight = parse_or_exit("--index-self-weight", val),
            "--index-neighbour-weight" => cfg.neighbour_weight = parse_or_exit("--index-neighbour-weight", val),
            "--index-relation-weight" => match val.split_once('=').and_then(|(r, w)| Some((Relation::from_name(r)?, w.parse().ok()?))) {
                Some((r, w)) => cfg.relation_weights[r as usize] = w,
                None => { eprintln!("Expected <Relation>=<weight>, got {val}"); process::exit(2); }
            },
            "--lang" => opts.lang = val.clone(),
            "--min-weight" => opts.min_weight = parse_or_exit("--min-weight", val),
            "--max-nodes" => opts.max_nodes = parse_or_exit("--max-nodes", val),
            "--exclude-relation" => opts.excluded_relations.push(Relation::from_name(val).unwrap_or_else(|| {
                eprintln!("Unknown relation: {val}");
                process::exit(2);
            })),
            other => {
                eprintln!("Unknown option: {other}");
                process::exit(2);
            }
        }
        i += 2;
    }
    if i < args.len() {
        eprintln!("Missing value for {}", args[i]);
        process::exit(2);
    }
    if !index_only {
        let s = compile_conceptnet(&input, &out, &opts)?;
        println!(
            "Compiled ConceptNet: {} lines -> {} assertions kept ({} dropped by --max-nodes) -> {} nodes, {} edges ({} inhibitory) -> {} (+ .lang)",
            s.lines_read, s.assertions_kept, s.dropped_by_node_cap, s.nodes, s.edges, s.inhibitory_edges, out.display()
        );
        input = out;
    }
    if cfg.rounds > 0 || index_only {
        let dest = indexed_out.unwrap_or_else(|| indexed_path(&input));
        let n = index_concepts(&input, &dest, &cfg)?;
        println!("Indexed {n} concept vectors ({cfg:?}) -> {}", dest.display());
    }
    Ok(())
}

fn run_teach_cmd(args: &[String]) -> io::Result<()> {
    let mut base = PathBuf::from("base.hdc");
    let mut personal = PathBuf::from("personal.hdc");
    let mut seed = PathBuf::from(DEFAULT_SEED);
    let mut spec_parts = Vec::new();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--base" if i + 1 < args.len() => { base = PathBuf::from(&args[i + 1]); i += 2; }
            "--personal" if i + 1 < args.len() => { personal = PathBuf::from(&args[i + 1]); i += 2; }
            "--seed" if i + 1 < args.len() => { seed = PathBuf::from(&args[i + 1]); i += 2; }
            val => { spec_parts.push(val.to_string()); i += 1; }
        }
    }
    let mut session = PeesoSession::open(&base, &personal, &seed, false)?;
    let resp = session.teach(&spec_parts.join(" "))?;
    println!("Taught [concept={}] {}", resp.concept_id, resp.text);
    Ok(())
}

/// Legacy: answers through the SNN hot/warm/cold tiers, retired for answering on 2026-12-19
/// (bench/2026-12-19-tiers). Kept because the phase-2/LOD/ConceptNet golden tests use it.
fn run_repl(args: &[String]) -> io::Result<()> {
    eprintln!("note: `run` is legacy (SNN tiers); `peeso-cli chat` is the answering path.");
    let (mut base, mut lods, mut personal) = (PathBuf::from("base.hdc"), Vec::<PathBuf>::new(), PathBuf::from("personal.hdc"));
    let (mut seed, mut trace, mut i) = (PathBuf::from(DEFAULT_SEED), false, 0);
    while i < args.len() {
        match args[i].as_str() {
            "--base" if i + 1 < args.len() => { base = PathBuf::from(&args[i + 1]); i += 2; }
            "--lod" if i + 1 < args.len() => { lods.push(PathBuf::from(&args[i + 1])); i += 2; }
            "--personal" if i + 1 < args.len() => { personal = PathBuf::from(&args[i + 1]); i += 2; }
            "--seed" if i + 1 < args.len() => { seed = PathBuf::from(&args[i + 1]); i += 2; }
            "--trace" => { trace = true; i += 1; }
            other => {
                eprintln!("Unknown option: {other}");
                process::exit(2);
            }
        }
    }
    let lod_refs: Vec<&std::path::Path> = lods.iter().map(PathBuf::as_path).collect();
    let mut session = PeesoSession::open_with_lods(&base, &lod_refs, &personal, &seed, trace)?;
    let lod_nodes: u64 = session.lod_mmaps().iter().map(|m| m.superblock().node_count).sum();
    println!(
        "peesoML REPL ready (base_nodes={}, lod_images={}, lod_nodes={}, bridges={}, trace={trace}). Type `/teach <cause> -> <action>: <explanation>` or `exit`.",
        session.base_mmap().superblock().node_count,
        session.lod_mmaps().len(),
        lod_nodes,
        session.kernel().warm.bridges.len()
    );

    let (stdin, net) = (io::stdin(), fairness::SafetyNet::builtin());
    let mut lines = stdin.lock().lines();
    loop {
        print!("peeso> ");
        io::stdout().flush()?;
        let Some(Ok(line)) = lines.next() else {
            break;
        };
        let query = line.trim();
        if query.is_empty() {
            continue;
        }
        if matches!(query, "exit" | "quit" | ":q") {
            break;
        }
        if query.starts_with("/teach") {
            match session.teach(query) {
                Ok(resp) => println!("Taught [concept={}] {} (saved to personal.hdc)", resp.concept_id, resp.text),
                Err(err) => println!("Teach syntax error: {err}"),
            }
            continue;
        }

        match session.query(query) {
            Some(resp) => {
                println!(
                    "[concept={} resonance={:.3}] {}",
                    resp.concept_id, resp.resonance, net.guard(resp.text)
                );
                print!("Feedback [1 = up, 0 = down, Enter = skip]: ");
                io::stdout().flush()?;
                let fb_line = lines.next().transpose()?.unwrap_or_default();
                let fb = Feedback::parse_input(&fb_line).unwrap_or(Feedback::Skip);
                if let Some(weight) = session.apply_feedback(fb)? {
                    println!("Updated personal.hdc synapse weight -> {weight:.3}");
                }
            }
            None => {
                println!("(no concept exceeded firing threshold; tip: `/teach <cause> -> <action>: <explanation>`)");
            }
        }
    }
    Ok(())
}

fn main() {
    let args: Vec<String> = env::args().collect();
    if args.len() < 2 {
        print_usage();
        process::exit(2);
    }
    maintenance_cmd::watch(&args);
    let res = match args[1].as_str() {
        "compile-base" => run_compile(&args[2..]),
        "compile-lod" => run_compile_lod(&args[2..]),
        "compile-conceptnet" | "index-concepts" => run_compile_conceptnet(&args[1..]),
        "teach" => run_teach_cmd(&args[2..]),
        "run" => run_repl(&args[2..]),
        "chat" | "answer-dev" | "memory" | "sense-ranks" | "missed" | "alias" | "think" | "serve" | "report" => chat::dispatch(&args[1], &args[2..]),
        "wikidata-fetch" | "compile-wikidata" => wikidata_cmd::run(&args[1], &args[2..]),
        "online" => online_cmd::run(&args[2..]),
        "compile-pack" => pack_cmd::run(&args[2..]),
        "watch" => watch_cmd::run(&args[2..]),
        "fairness" => fairness_cmd::run(&args[2..]),
        "train-guess" => guess_cmd::run(&args[2..]),
        "compile-near" => near_cmd::run(&args[2..]),
        "compile-dictionary" => dictionary_cmd::run(&args[2..]),
        "conflicts" => conflicts_cmd::run(&args[2..]),
        "maintenance" => maintenance_cmd::run(&args[2..]),
        "audit" => audit_cmd::run(&args[2..]),
        "setup" | "account" | "device" => account_cmd::run(&args[1], &args[2..]),
        _ => {
            print_usage();
            process::exit(2);
        }
    };
    if let Err(err) = res {
        eprintln!("Error: {err}");
        process::exit(1);
    }
}
