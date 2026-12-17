use std::env;
use std::io::{self, BufRead, Write};
use std::path::PathBuf;
use std::process;

use peeso_cli::{Feedback, PeesoSession, compile_base, compile_lod};

const DEFAULT_SEED: &str = "data/common_sense_seed.toml";

fn print_usage() {
    eprintln!("Usage:");
    eprintln!("  peeso-cli compile-base [--seed <toml>] [--out <base.hdc>]");
    eprintln!("  peeso-cli compile-lod --catalog <lod-data.json> --rdf-dir <dir> --out <lod_base.hdc> [--max-nodes <N>]");
    eprintln!("  peeso-cli teach --base <base.hdc> --personal <personal.hdc> \"<cause> -> <action>: <explanation>\"");
    eprintln!("  peeso-cli run --base <base.hdc> [--lod <lod_base.hdc>] --personal <personal.hdc> [--seed <toml>] [--trace]");
}

fn run_compile(args: &[String]) -> io::Result<()> {
    let mut seed = PathBuf::from(DEFAULT_SEED);
    let mut out = PathBuf::from("base.hdc");
    let mut positional = Vec::new();
    let mut i = 0;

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
    let mut max_nodes: usize = 1_000_000;
    let mut i = 0;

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
    println!(
        "Compiled LOD: {} datasets loaded ({} filtered) -> {} nodes, {} edges -> {}",
        stats.datasets_loaded,
        stats.datasets_filtered,
        stats.nodes,
        stats.edges,
        out.display()
    );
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

fn run_repl(args: &[String]) -> io::Result<()> {
    let mut base = PathBuf::from("base.hdc");
    let mut lod: Option<PathBuf> = None;
    let mut personal = PathBuf::from("personal.hdc");
    let mut seed = PathBuf::from(DEFAULT_SEED);
    let mut trace = false;
    let mut i = 0;

    while i < args.len() {
        match args[i].as_str() {
            "--base" if i + 1 < args.len() => { base = PathBuf::from(&args[i + 1]); i += 2; }
            "--lod" if i + 1 < args.len() => { lod = Some(PathBuf::from(&args[i + 1])); i += 2; }
            "--personal" if i + 1 < args.len() => { personal = PathBuf::from(&args[i + 1]); i += 2; }
            "--seed" if i + 1 < args.len() => { seed = PathBuf::from(&args[i + 1]); i += 2; }
            "--trace" => { trace = true; i += 1; }
            other => {
                eprintln!("Unknown option: {other}");
                process::exit(2);
            }
        }
    }

    let mut session = PeesoSession::open_with_lod(&base, lod.as_deref(), &personal, &seed, trace)?;
    let lod_nodes = session.lod_mmap().map_or(0, |m| m.superblock().node_count);
    println!(
        "peesoML REPL ready (base_nodes={}, lod_nodes={}, bridges={}, trace={trace}). Type `/teach <cause> -> <action>: <explanation>` or `exit`.",
        session.base_mmap().superblock().node_count,
        lod_nodes,
        session.kernel().warm.bridges.len()
    );

    let stdin = io::stdin();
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
                    resp.concept_id, resp.resonance, resp.text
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

    let res = match args[1].as_str() {
        "compile-base" => run_compile(&args[2..]),
        "compile-lod" => run_compile_lod(&args[2..]),
        "teach" => run_teach_cmd(&args[2..]),
        "run" => run_repl(&args[2..]),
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
