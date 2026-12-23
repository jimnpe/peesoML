//! `peeso-cli chat` (the answering REPL), `peeso-cli answer-dev` (cut-off sweep) and
//! `peeso-cli memory` (see, search, edit and delete personal records).

mod converse;
mod memory;
mod memory_online;
mod offers;
mod review;
mod web;

use std::io::{self, BufRead, Write};
use std::path::PathBuf;
use std::process;

use answer::{Answerer, Config, Sources, dev};
use offers::{Offers, Search};

pub const USAGE: &str = "  peeso-cli chat ... [--search | --search-always] [--think] [--no-missed]   ask before looking things up, or always look them up; think about open questions later; keep no missed-questions log
  peeso-cli missed list [open|labelled|ignored] | label <id> <type> [key words] | ignore <id> | delete <id> | export  [--personal personal.hdc]
  peeso-cli think [chat's source options] | think list | think delete <id>  [--personal personal.hdc]";

struct Opts {
    sources: Sources,
    templates: PathBuf,
    personal: PathBuf,
    dev: PathBuf,
    cfg: Config,
    echo: bool,
    senses: bool,
    min_shared: usize,
    search: Search,
    missed: bool,
    think: bool,
    inherit: bool,
    conv: converse::Settings,
    fairness: Option<fairness::Paths>,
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
        search: Search::Off,
        missed: true,
        think: false,
        inherit: false,
        conv: converse::Settings::new(),
        fairness: Some(fairness::Paths::default()),
    };
    let mut i = 0;
    while i < args.len() {
        let flag = args[i].as_str();
        if flag == "--no-fairness" {
            o.fairness = None;
            i += 1;
            continue;
        }
        if matches!(flag, "--search" | "--search-always" | "--no-missed" | "--think") {
            match flag {
                "--search" if o.search == Search::Off => o.search = Search::Ask,
                "--search-always" => o.search = Search::Always,
                "--no-missed" => o.missed = false,
                "--think" => o.think = true,
                _ => {}
            }
            i += 1;
            continue;
        }
        if flag == "--echo" || flag == "--no-senses" || flag == "--inherit" || flag == "--no-inherit" {
            // Inheritance is off unless asked for; --no-inherit is kept for old scripts.
            o.inherit = (o.inherit || flag == "--inherit") && flag != "--no-inherit";
            o.echo |= flag == "--echo";
            o.senses &= flag != "--no-senses";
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
            "--usage" | "--groups" | "--reviewed" | "--fairness-dir" => {
                let p = o.fairness.get_or_insert_with(fairness::Paths::default);
                let v = PathBuf::from(v);
                match flag {
                    "--usage" => p.usage = Some(v),
                    "--groups" => p.groups = v,
                    "--fairness-dir" => p.set_dir(&v),
                    _ => p.reviewed = v,
                }
            }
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
        "missed" => review::missed(args),
        "think" => run_think(args),
        _ => memory::run(args),
    }
}

/// The answerer and the online overlay the options ask for.
fn open(o: &Opts) -> io::Result<(Answerer, PathBuf)> {
    let mut a = Answerer::open_sources(&o.sources, &o.templates, &o.personal, o.cfg)?;
    (a.knowledge.senses, a.knowledge.min_shared, a.knowledge.inherit) = (o.senses, o.min_shared, o.inherit);
    a.knowledge.fairness = o.fairness.as_ref().map(|p| fairness::Check::open(p, &o.personal)).transpose()?;
    Ok((a, o.sources.online.first().cloned().unwrap_or_else(|| PathBuf::from("online.hdc"))))
}

/// `peeso-cli think`: the waiting questions, for a nightly job. The answers wait for the next chat.
fn run_think(args: &[String]) -> io::Result<()> {
    if review::queue(args)? {
        return Ok(());
    }
    let o = parse(args);
    let (mut a, overlay) = open(&o)?;
    let mut web = (o.search != Search::Off).then(|| web::Web::new(overlay));
    println!("Thought about {} question(s).", offers::think(&mut a, &o.personal, web.as_mut())?);
    Ok(())
}

fn run_chat(args: &[String]) -> io::Result<()> {
    let o = parse(args);
    let (mut a, overlay) = open(&o)?;
    let merge_log = o.personal.with_file_name("sense-merges.log");
    // Search is off unless asked for; it writes only to the online overlay.
    let mut offers = Offers::new(&o.personal, overlay, o.search, o.missed, o.think);
    let mut logged = std::collections::HashSet::new();
    let mut gate = converse::Gate::open(&o.conv, o.personal.with_file_name("converse-rejections.log"))?;
    if gate.on() {
        eprintln!("The conversational engine is on (model {}).", o.conv.model.display());
    }
    eprintln!(
        "peesoML chat ready ({} remembered; plain {}, ratio {}, seed match {}, recall {}). Type `exit` to leave.",
        a.personal.count(), o.cfg.plain, o.cfg.ratio, o.cfg.seed_match, o.cfg.recall
    );
    for line in offers.report(&mut a)? {
        println!("{}", a.net.guard(line));
    }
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
        // The engine phrases replies that state facts; search acts only on "I don't know".
        let text = offers.turn(&mut a, q, &mut gate)?;
        // After answering: the benchmark's clock stops at the echoed question.
        if o.echo {
            println!("> {q}");
        }
        // Sense merges are logged once per session, so they can be audited.
        let fresh: Vec<String> = a.knowledge.merges.borrow_mut().drain(..).filter(|m| logged.insert(m.clone())).collect();
        if !fresh.is_empty() {
            let mut f = std::fs::OpenOptions::new().create(true).append(true).open(&merge_log)?;
            for m in fresh {
                writeln!(f, "{}\t{m}", online::today())?;
            }
        }
        // The content gate, then the last gate: whatever wrote the reply, it is checked before it is shown.
        let text = if gate.allowed(&text) { text } else { converse::WITHHELD.to_string() };
        println!("{}", a.net.guard(text));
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
    a.knowledge.fairness = o.fairness.as_ref().map(|p| fairness::Check::open(p, &tmp)).transpose()?;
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
