use std::env;
use std::io::{self, BufRead, Write};
use std::path::PathBuf;
use std::process;

use peeso_cli::{Feedback, PeesoSession, compile_base};

const DEFAULT_SEED: &str = "data/common_sense_seed.toml";

fn print_usage() {
    eprintln!("Usage:");
    eprintln!("  peeso-cli compile-base [--seed <toml>] [--out <base.hdc>]");
    eprintln!("  peeso-cli run --base <base.hdc> --personal <personal.hdc> [--seed <toml>] [--trace]");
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

fn run_repl(args: &[String]) -> io::Result<()> {
    let mut base = PathBuf::from("base.hdc");
    let mut personal = PathBuf::from("personal.hdc");
    let mut seed = PathBuf::from(DEFAULT_SEED);
    let mut trace = false;
    let mut i = 0;

    while i < args.len() {
        match args[i].as_str() {
            "--base" if i + 1 < args.len() => {
                base = PathBuf::from(&args[i + 1]);
                i += 2;
            }
            "--personal" if i + 1 < args.len() => {
                personal = PathBuf::from(&args[i + 1]);
                i += 2;
            }
            "--seed" if i + 1 < args.len() => {
                seed = PathBuf::from(&args[i + 1]);
                i += 2;
            }
            "--trace" => {
                trace = true;
                i += 1;
            }
            other => {
                eprintln!("Unknown option: {other}");
                process::exit(2);
            }
        }
    }

    let mut session = PeesoSession::open(&base, &personal, &seed, trace)?;
    println!(
        "peesoML REPL ready (nodes={}, bridges={}, trace={trace}). Type `exit` to quit.",
        session.base_mmap().superblock().node_count,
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

        match session.query(query) {
            Some(resp) => {
                println!(
                    "[concept={} resonance={:.3}] {}",
                    resp.concept_id, resp.resonance, resp.text
                );
                print!("Feedback [1 = 👍, 0 = 👎, Enter = skip]: ");
                io::stdout().flush()?;
                let fb_line = lines.next().transpose()?.unwrap_or_default();
                let fb = Feedback::parse_input(&fb_line).unwrap_or(Feedback::Skip);
                if let Some(weight) = session.apply_feedback(fb)? {
                    println!("Updated personal.hdc synapse weight -> {weight:.3}");
                }
            }
            None => {
                println!("(no concept exceeded firing threshold)");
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
