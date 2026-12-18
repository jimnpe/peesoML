//! `peeso-cli chat` (the answering REPL) and `peeso-cli answer-dev` (threshold sweep).

use std::io::{self, BufRead, Write};
use std::path::PathBuf;
use std::process;

use answer::{Answerer, Config, dev};

struct Opts {
    concepts: PathBuf,
    templates: PathBuf,
    personal: PathBuf,
    dev: PathBuf,
    cfg: Config,
    echo: bool,
}

fn parse(args: &[String]) -> Opts {
    let mut o = Opts {
        concepts: PathBuf::from("conceptnet.hdc"),
        templates: PathBuf::from("data/answer.lang"),
        personal: PathBuf::from("personal.hdc"),
        dev: PathBuf::from("data/answer_dev.tsv"),
        cfg: Config::default(),
        echo: false,
    };
    let mut i = 0;
    while i < args.len() {
        let flag = args[i].as_str();
        if flag == "--echo" {
            o.echo = true;
            i += 1;
            continue;
        }
        let Some(v) = args.get(i + 1) else {
            eprintln!("{flag} needs a value");
            process::exit(2);
        };
        let num = |v: &str| v.parse::<f32>().unwrap_or_else(|_| { eprintln!("{flag}: not a number"); process::exit(2) });
        match flag {
            "--concepts" => o.concepts = PathBuf::from(v),
            "--templates" => o.templates = PathBuf::from(v),
            "--personal" => o.personal = PathBuf::from(v),
            "--dev" => o.dev = PathBuf::from(v),
            "--fact-threshold" => o.cfg.fact_threshold = num(v),
            "--recall-threshold" => o.cfg.recall_threshold = num(v),
            other => {
                eprintln!("Unknown option: {other}");
                process::exit(2);
            }
        }
        i += 2;
    }
    o
}

/// Peak resident memory of this process, in MB.
fn peak_mb() -> f64 {
    wonder::sequence::peak_rss_mb()
}

pub fn run_chat(args: &[String]) -> io::Result<()> {
    let o = parse(args);
    let mut a = Answerer::open(&o.concepts, &o.templates, &o.personal, o.cfg)?;
    eprintln!(
        "peesoML chat ready ({} remembered; fact threshold {}, recall threshold {}). Type `exit` to leave.",
        a.personal.count(), o.cfg.fact_threshold, o.cfg.recall_threshold
    );
    let stdin = io::stdin();
    for line in stdin.lock().lines() {
        let line = line?;
        let q = line.trim();
        if q.is_empty() {
            continue;
        }
        if matches!(q, "exit" | "quit" | ":q") {
            break;
        }
        let reply = a.answer(q)?;
        if o.echo {
            println!("> {q}");
        }
        println!("{}", reply.text);
        io::stdout().flush()?;
    }
    eprintln!("peak memory {:.0} MB", peak_mb());
    Ok(())
}

pub fn run_dev(args: &[String]) -> io::Result<()> {
    let o = parse(args);
    let tmp = std::env::temp_dir().join(format!("peeso_answer_dev_{}.hdc", process::id()));
    let mut a = Answerer::open(&o.concepts, &o.templates, &tmp, o.cfg)?;
    let items = dev::load(&o.dev)?;
    let (ft, rows) = dev::sweep_facts(&a, &items);
    println!("fact threshold | correct | wrong | don't know\n---|---|---|---");
    for r in &rows {
        println!("{:.1} | {} | {} | {}", r.0, r.1, r.2, r.3);
    }
    let (rt, rows) = dev::sweep_recall(&mut a, &items)?;
    println!("\nrecall threshold | correct | wrong | don't know\n---|---|---|---");
    for r in &rows {
        println!("{:.2} | {} | {} | {}", r.0, r.1, r.2, r.3);
    }
    println!("\nchosen: fact threshold {ft:.1}, recall threshold {rt:.2} (score = correct - 2 x wrong; ties go higher)");
    for p in [tmp.clone(), PathBuf::from(format!("{}.lang", tmp.display()))] {
        let _ = std::fs::remove_file(p);
    }
    eprintln!("peak memory {:.0} MB", peak_mb());
    Ok(())
}
