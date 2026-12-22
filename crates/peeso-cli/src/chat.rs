//! `peeso-cli chat` (the answering REPL), `peeso-cli answer-dev` (cut-off sweep) and
//! `peeso-cli memory` (see, search, edit and delete personal records).

mod converse;
mod memory;
mod memory_online;
mod web;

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
    senses: bool,
    min_shared: usize,
    search: bool,
    inherit: bool,
    conv: converse::Settings,
}

fn parse(args: &[String]) -> Opts {
    let mut o = Opts {
        sources: Sources::default(),
        templates: PathBuf::from("data/answer.lang"),
        personal: PathBuf::from("personal.hdc"),
        dev: PathBuf::from("data/answer_dev.tsv"),
        cfg: Config::default(),
        echo: false,
        senses: true,
        min_shared: answer::sense_pool::MIN_SHARED,
        search: false,
        inherit: false,
        conv: converse::Settings::new(),
    };
    let mut i = 0;
    while i < args.len() {
        let flag = args[i].as_str();
        if flag == "--echo" || flag == "--no-senses" || flag == "--search" || flag == "--inherit" || flag == "--no-inherit" {
            // Inheritance is off unless asked for; --no-inherit is kept for old scripts.
            o.inherit = (o.inherit || flag == "--inherit") && flag != "--no-inherit";
            o.echo |= flag == "--echo";
            o.senses &= flag != "--no-senses";
            o.search |= flag == "--search";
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
            "--wikidata" => o.sources.wikidata.push(PathBuf::from(v)),
            "--online" => o.sources.online.push(PathBuf::from(v)),
            "--pack" => o.sources.packs.push(PathBuf::from(v)),
            "--seed" => o.sources.seed = Some(PathBuf::from(v)),
            "--templates" => o.templates = PathBuf::from(v),
            "--personal" => o.personal = PathBuf::from(v),
            "--dev" => o.dev = PathBuf::from(v),
            "--plain" => o.cfg.plain = num(v),
            "--ratio" => o.cfg.ratio = num(v),
            "--seed-match" => o.cfg.seed_match = num(v),
            "--recall-threshold" => o.cfg.recall = num(v),
            "--min-shared" => o.min_shared = num(v) as usize,
            "--converse" => o.conv.on = match v.as_str() {
                "on" => true,
                "off" => false,
                _ => {
                    eprintln!("--converse takes on or off");
                    process::exit(2)
                }
            },
            "--converse-model" => o.conv.model = PathBuf::from(v),
            "--data" => o.conv.data = PathBuf::from(v),
            "--accounts" => o.conv.accounts = PathBuf::from(v),
            "--account" => o.conv.account = Some(v.clone()),
            "--device" => o.conv.device = Some(v.clone()),
            other => {
                eprintln!("Unknown option: {other}");
                process::exit(2);
            }
        }
        i += 2;
    }
    let s = &o.sources;
    // ConceptNet is the default source only when no knowledge source was named at all, so a
    // base without ConceptNet (the container's first-run base) still answers.
    if s.conceptnet.is_empty() && s.lod.is_empty() && s.wikidata.is_empty() && s.packs.is_empty() && s.seed.is_none() {
        o.sources.conceptnet.push(PathBuf::from("conceptnet.hdc"));
    }
    o
}

/// Peak resident memory of this process, in MB.
fn peak_mb() -> f64 {
    wonder::sequence::peak_rss_mb()
}

pub fn dispatch(cmd: &str, args: &[String]) -> io::Result<()> {
    match cmd {
        "chat" => run_chat(args),
        "answer-dev" => run_dev(args),
        "sense-ranks" => run_sense_ranks(args),
        _ => memory::run(args),
    }
}

fn run_chat(args: &[String]) -> io::Result<()> {
    let o = parse(args);
    let mut a = Answerer::open_sources(&o.sources, &o.templates, &o.personal, o.cfg)?;
    (a.knowledge.senses, a.knowledge.min_shared, a.knowledge.inherit) = (o.senses, o.min_shared, o.inherit);
    let merge_log = o.personal.with_file_name("sense-merges.log");
    // Search is off unless asked for; it writes only to the online overlay.
    let mut web = o.search.then(|| web::Web::new(o.sources.online.first().cloned().unwrap_or_else(|| PathBuf::from("online.hdc"))));
    let mut logged = std::collections::HashSet::new();
    let mut gate = converse::Gate::open(&o.conv, o.personal.with_file_name("converse-rejections.log"))?;
    if gate.on() {
        eprintln!("The conversational engine is on (model {}).", o.conv.model.display());
    }
    eprintln!(
        "peesoML chat ready ({} remembered; plain {}, ratio {}, seed match {}, recall {}). Type `exit` to leave.",
        a.personal.count(), o.cfg.plain, o.cfg.ratio, o.cfg.seed_match, o.cfg.recall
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
        // Sense merges are logged once per session, so they can be audited.
        let fresh: Vec<String> = a.knowledge.merges.borrow_mut().drain(..).filter(|m| logged.insert(m.clone())).collect();
        if !fresh.is_empty() {
            let mut f = std::fs::OpenOptions::new().create(true).append(true).open(&merge_log)?;
            for m in fresh {
                writeln!(f, "{}\t{m}", online::today())?;
            }
        }
        if o.echo {
            println!("> {q}");
        }
        // The engine phrases replies that state facts; search acts only on "I don't know".
        let text = match web.as_mut() {
            Some(w) if reply.tier == answer::Tier::DontKnow => w.answer(&mut a, q, reply)?,
            _ => gate.say(&a, &reply)?,
        };
        let text = if gate.allowed(&text) { text } else { converse::WITHHELD.to_string() };
        println!("{text}");
        io::stdout().flush()?;
    }
    eprintln!("peak memory {:.0} MB", peak_mb());
    Ok(())
}

fn run_dev(args: &[String]) -> io::Result<()> {
    let o = parse(args);
    let tmp = std::env::temp_dir().join(format!("peeso_answer_dev_{}.hdc", process::id()));
    let mut a = Answerer::open_sources(&o.sources, &o.templates, &tmp, o.cfg)?;
    (a.knowledge.senses, a.knowledge.min_shared) = (o.senses, o.min_shared);
    let items = dev::load(&o.dev)?;
    let prepared = dev::prepare(&a, &items);
    let (best, mut rows) = dev::sweep(&prepared, o.cfg);
    println!("{} knowledge questions. Score = right - 2 wrong (mixed and don't know 0).\n", prepared.items.len());
    println!("plain | ratio | seed match | right | mixed | wrong | don't know | score\n---|---|---|---|---|---|---|---");
    let line = |c: &Config, n: &dev::Counts| format!("{:.1} | {:.1} | {:.2} | {} | {} | {} | {} | {:.0}", c.plain, c.ratio, c.seed_match, n.right, n.mixed, n.wrong, n.dont_know, n.score());
    rows.sort_by(|a, b| b.1.score().total_cmp(&a.1.score()).then(b.0.plain.total_cmp(&a.0.plain)).then(b.0.ratio.total_cmp(&a.0.ratio)).then(b.0.seed_match.total_cmp(&a.0.seed_match)));
    for (c, n) in rows.iter().take(15) {
        println!("{}", line(c, n));
    }
    println!("... ({} settings in all)", rows.len());
    for ratio in dev::RATIO_GRID {
        if let Some((c, n)) = rows.iter().find(|r| r.0.ratio == ratio) {
            println!("best with ratio {ratio:.1}: {}", line(c, n));
        }
    }
    let (strong, judged) = dev::strong_cutoff(&prepared, &best);
    println!("\nStrong-fact cut-off (single-source HasProperty facts shown, judged one by one): {strong} (in use: {})", answer::STRONG);
    println!("drawn property questions still waiting for a label (`?`): {}", dev::waiting(&o.dev).unwrap_or(0));
    for (q, ans, w, v) in &judged {
        println!("- {q} -> {ans}: weight {w:.2}, {}", v.name());
    }
    let (rt, rrows) = dev::sweep_recall(&mut a, &items)?;
    println!("\nrecall threshold | correct | wrong | don't know\n---|---|---|---");
    for r in &rrows {
        println!("{:.2} | {} | {} | {}", r.0, r.1, r.2, r.3);
    }
    println!("\nchosen: plain {:.1}, ratio {:.1}, seed match {:.2}, recall {rt:.2} (ties go to the more careful setting)", best.plain, best.ratio, best.seed_match);
    println!("\nPer question at the chosen setting:");
    for (item, intent, facts) in &prepared.items {
        let (shown, tier) = answer::choose(intent, facts, &best);
        let verdict = dev::judge(intent, &shown, tier, &item.expected).name();
        let names: Vec<String> = shown.iter().map(|f| format!("{} ({:.1}, {} src)", f.answer(), f.confidence(), f.sources)).collect();
        println!("- {} -> {verdict}: {}", item.question, names.join("; "));
    }
    // One-hop inheritance on the questions the chosen setting leaves at "I don't know".
    let mut inh = dev::Counts::default();
    println!("\nInheritance (one hop through IsA parents) on \"I don't know\" questions:");
    for (item, intent, facts) in &prepared.items {
        let (_, tier) = answer::choose(intent, facts, &best);
        if tier != answer::Tier::DontKnow || !o.inherit {
            continue;
        }
        let Some(h) = answer::inherit::inherit(&a.knowledge, &best, intent, &item.question) else { continue };
        let v = dev::judge(intent, &h.facts, answer::Tier::Inherited, &item.expected);
        dev::tally(&mut inh, v);
        let list: Vec<&str> = h.facts.iter().map(|f| f.answer()).collect();
        println!("- {} -> {} (as {}: {})", item.question, v.name(), h.parent.answer(), list.join(", "));
    }
    println!("inherited answers: {} right, {} mixed, {} wrong (each replaces a don't know; score change {:+.0})", inh.right, inh.mixed, inh.wrong, inh.score());
    let mut merges: Vec<String> = a.knowledge.merges.borrow().clone();
    merges.sort();
    merges.dedup();
    println!("\nSense merges (min shared facts {}): {}", o.min_shared, merges.len());
    for m in &merges {
        println!("- {m}");
    }
    for p in [".records", ".audit.log"].map(|x| PathBuf::from(format!("{}{x}", tmp.display()))).into_iter().chain([tmp.clone()]) {
        let _ = std::fs::remove_file(p);
    }
    eprintln!("peak memory {:.0} MB", peak_mb());
    Ok(())
}

/// `sense-ranks --wordnet <dict> --out <image>.senseranks`: WordNet 3.0's sense order.
fn run_sense_ranks(args: &[String]) -> io::Result<()> {
    let get = |flag: &str| args.iter().position(|a| a == flag).and_then(|i| args.get(i + 1)).map(PathBuf::from);
    let (Some(dict), Some(out)) = (get("--wordnet"), get("--out")) else {
        eprintln!("sense-ranks needs --wordnet <dict dir> and --out <image>.senseranks");
        process::exit(2);
    };
    let text = answer::senses::build_ranks(&dict)?;
    std::fs::write(&out, &text)?;
    eprintln!("{} sense ranks -> {}", text.lines().filter(|l| !l.starts_with('#')).count(), out.display());
    Ok(())
}
