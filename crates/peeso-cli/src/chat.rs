//! `peeso-cli chat` (the answering REPL), `peeso-cli answer-dev` (cut-off sweep) and
//! `peeso-cli memory` (see, search, edit and delete personal records).

mod converse;
mod devlist;
mod memory;
mod memory_online;
mod offers;
mod place;
mod review;
mod web;

use std::io::{self, Write};
use std::path::PathBuf;
use std::process;

use answer::{Answerer, Config, Sources};
use offers::{Offers, Search};
use place::{Event, Lookup};

use crate::setup_cmd::Settings;

pub const USAGE: &str = "  peeso-cli chat ... [--search | --search-always] [--think] [--no-missed] [--country <code>] [--locate] [--no-crisis-lookup]   ask before looking things up, or always look them up; think about open questions later; keep no missed-questions log
  peeso-cli missed list [open|labelled|ignored] | label <id> <type> [key words] | ignore <id> | delete <id> | export  [--personal personal.hdc]
  peeso-cli alias list | delete <word>  [--personal personal.hdc]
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
    country: Option<String>,
    locate: bool,
    crisis_lookup: bool,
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
        country: None,
        locate: false,
        crisis_lookup: true,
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
        if matches!(flag, "--search" | "--search-always" | "--no-missed" | "--think" | "--locate" | "--no-crisis-lookup") {
            match flag {
                "--search" if o.search == Search::Off => o.search = Search::Ask,
                "--search-always" => o.search = Search::Always,
                "--no-missed" => o.missed = false,
                "--think" => o.think = true,
                "--locate" => o.locate = true,
                "--no-crisis-lookup" => o.crisis_lookup = false,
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
            "--country" => o.country = Some(v.to_string()),
            "--concepts" => o.sources.conceptnet.push(PathBuf::from(v)),
            "--lod" => o.sources.lod.push(PathBuf::from(v)),
            "--wikidata" => o.sources.wikidata.push(PathBuf::from(v)),
            "--online" => o.sources.online.push(PathBuf::from(v)),
            "--pack" => o.sources.packs.push(PathBuf::from(v)),
            "--almanac" => o.sources.almanacs.push(PathBuf::from(v)),
            "--dictionary" => o.sources.dictionaries.push(PathBuf::from(v)),
            "--seed" => o.sources.seed = Some(PathBuf::from(v)),
            "--templates" => o.templates = PathBuf::from(v),
            "--personal" => o.personal = PathBuf::from(v),
            "--dev" => o.dev = PathBuf::from(v),
            "--plain" => o.cfg.plain = num(v),
            "--ratio" => o.cfg.ratio = num(v),
            "--seed-match" => o.cfg.seed_match = num(v),
            "--recall-threshold" => o.cfg.recall = num(v),
            "--min-shared" => o.min_shared = num(v) as usize,
            "--converse" | "--converse-model" | "--data" | "--accounts" | "--account" | "--device" => o.conv.set(flag, v),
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
    // Set for this run, else for this container, else at setup.
    let kept = Settings::open(&o.personal);
    o.country = o.country.or_else(|| std::env::var("PEESO_COUNTRY").ok().filter(|c| !c.trim().is_empty())).or(kept.country);
    o.crisis_lookup &= kept.crisis_lookup;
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
        "answer-dev" => devlist::run_dev(args),
        "sense-ranks" => run_sense_ranks(args),
        "missed" => review::missed(args),
        "alias" => review::alias(args),
        "think" => run_think(args),
        _ => memory::run(args),
    }
}

/// The answerer and the online overlay the options ask for.
fn open(o: &Opts) -> io::Result<(Answerer, PathBuf)> {
    let mut a = Answerer::open_sources(&o.sources, &o.templates, &o.personal, o.cfg)?;
    (a.knowledge.senses, a.knowledge.min_shared, a.knowledge.inherit) = (o.senses, o.min_shared, o.inherit);
    a.knowledge.fairness = o.fairness.as_ref().map(|p| fairness::Check::open(p, &o.personal)).transpose()?;
    a.place = answer::crisis::here(o.country.as_deref());
    if let Some(c) = o.country.as_ref().filter(|_| a.place.line.is_none()) {
        eprintln!("No crisis line is stored for \"{c}\"; peesoML would give an international directory instead.");
    }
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
    a.place.may_look_up = o.crisis_lookup && o.country.is_none();
    let mut lookup = Lookup::new(&o.personal);
    if o.country.is_none() {
        if a.place.may_look_up {
            eprintln!("(no country set: if someone seems to be in danger, it is looked up from your IP address, to give the right helpline. `peeso-cli setup` explains and changes this)");
        }
        if o.locate {
            lookup.daily();
        }
    }
    lookup.read_lines();
    while let Some(event) = lookup.next() {
        let line = match event {
            Event::Line(l) => l?,
            Event::Country(found) => {
                if let Some(text) = a.located(found.as_deref()) {
                    println!("{}", a.net.guard(text));
                    io::stdout().flush()?;
                }
                continue;
            }
        };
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
        // Only now, so the reply never waits for them.
        offers.settle()?;
        if a.place.wants_lookup() {
            lookup.now();
        }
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
