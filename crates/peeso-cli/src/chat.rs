//! `peeso-cli chat` (the answering REPL) and `peeso-cli answer-dev` (threshold sweep).

use std::io::{self, BufRead, Write};
use std::path::PathBuf;
use std::process;

use answer::{Answerer, Config, Sources, dev};

struct Opts {
    sources: Sources,
    templates: PathBuf,
    personal: PathBuf,
    dev: PathBuf,
    cfg: Config,
    echo: bool,
}

fn parse(args: &[String]) -> Opts {
    let mut o = Opts {
        sources: Sources::default(),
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
            "--concepts" => o.sources.conceptnet.push(PathBuf::from(v)),
            "--lod" => o.sources.lod.push(PathBuf::from(v)),
            "--seed" => o.sources.seed = Some(PathBuf::from(v)),
            "--templates" => o.templates = PathBuf::from(v),
            "--personal" => o.personal = PathBuf::from(v),
            "--dev" => o.dev = PathBuf::from(v),
            "--plain" => o.cfg.plain = num(v),
            "--hedge" => o.cfg.hedge = num(v),
            "--seed-match" => o.cfg.seed_match = num(v),
            "--recall-threshold" => o.cfg.recall = num(v),
            other => {
                eprintln!("Unknown option: {other}");
                process::exit(2);
            }
        }
        i += 2;
    }
    if o.sources.conceptnet.is_empty() {
        o.sources.conceptnet.push(PathBuf::from("conceptnet.hdc"));
    }
    o
}

/// Peak resident memory of this process, in MB.
fn peak_mb() -> f64 {
    wonder::sequence::peak_rss_mb()
}

pub fn run_chat(args: &[String]) -> io::Result<()> {
    let o = parse(args);
    let mut a = Answerer::open_sources(&o.sources, &o.templates, &o.personal, o.cfg)?;
    eprintln!(
        "peesoML chat ready ({} remembered; plain {}, hedge {}, seed match {}, recall {}). Type `exit` to leave.",
        a.personal.count(), o.cfg.plain, o.cfg.hedge, o.cfg.seed_match, o.cfg.recall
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
    let mut a = Answerer::open_sources(&o.sources, &o.templates, &tmp, o.cfg)?;
    let items = dev::load(&o.dev)?;
    let prepared = dev::prepare(&a, &items);
    let (best, mut rows) = dev::sweep_tiers(&prepared, o.cfg);
    println!("{} knowledge questions. Score = right - 2 wrong + 0.5 hedged right - 0.5 hedged wrong.\n", prepared.items.len());
    println!("plain | hedge | seed match | right | hedged right | wrong | hedged wrong | don't know | score\n---|---|---|---|---|---|---|---|---");
    let line = |c: &Config, n: &dev::Counts| format!("{:.1} | {:.1} | {:.2} | {} | {} | {} | {} | {} | {:.1}", c.plain, c.hedge, c.seed_match, n.right, n.hedged_right, n.wrong, n.hedged_wrong, n.dont_know, n.score());
    rows.sort_by(|a, b| b.1.score().total_cmp(&a.1.score()).then(b.0.plain.total_cmp(&a.0.plain)).then(b.0.hedge.total_cmp(&a.0.hedge)));
    for (c, n) in rows.iter().take(15) {
        println!("{}", line(c, n));
    }
    println!("... ({} settings in all)", rows.len());
    let (rt, rrows) = dev::sweep_recall(&mut a, &items)?;
    println!("\nrecall threshold | correct | wrong | don't know\n---|---|---|---");
    for r in &rrows {
        println!("{:.2} | {} | {} | {}", r.0, r.1, r.2, r.3);
    }
    println!("\nchosen: plain {:.1}, hedge {:.1}, seed match {:.2}, recall {rt:.2} (ties go to the more careful setting)", best.plain, best.hedge, best.seed_match);
    println!("\nPer question at the chosen setting:");
    for (item, intent, facts) in &prepared.items {
        let (shown, tier) = answer::select(facts, &best);
        let verdict = match dev::judge(intent, &shown, tier, &item.expected) {
            None => "don't know",
            Some(true) if tier == answer::Tier::Hedged => "hedged right",
            Some(false) if tier == answer::Tier::Hedged => "hedged wrong",
            Some(true) => "right",
            Some(false) => "wrong",
        };
        let names: Vec<String> = shown.iter().map(|f| format!("{} ({:.1}, {} src)", f.answer(), f.confidence(), f.sources)).collect();
        println!("- {} -> {verdict}: {}", item.question, names.join("; "));
    }
    for p in [tmp.clone(), PathBuf::from(format!("{}.lang", tmp.display()))] {
        let _ = std::fs::remove_file(p);
    }
    eprintln!("peak memory {:.0} MB", peak_mb());
    Ok(())
}
