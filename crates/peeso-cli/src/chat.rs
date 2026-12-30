//! `peeso-cli chat` (the answering REPL), `peeso-cli answer-dev` (cut-off sweep) and
//! `peeso-cli memory` (see, search, edit and delete personal records).

mod cite;
mod converse;
mod devlist;
mod memory;
mod memory_online;
mod offers;
mod opts;
mod pages;
mod person;
mod place;
mod report_cmd;
mod reporting;
mod review;
mod serve;
mod web;

use std::collections::HashSet;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process;
use std::time::Instant;

use answer::Answerer;
use offers::{Offers, Search};
use opts::{Opts, parse};
use place::{Event, Lookup};
use reporting::Reporting;
use reports::Message;

pub const USAGE: &str = "  peeso-cli chat ... [--search | --search-always] [--think] [--no-missed] [--country <code>] [--locate] [--no-crisis-lookup]   ask before looking things up, or always look them up; think about open questions later; keep no missed-questions log
  peeso-cli missed list [open|labelled|ignored] | label <id> <type> [key words] | ignore <id> | delete <id> | export  [--personal personal.hdc]
  peeso-cli alias list | delete <word>  [--personal personal.hdc]
  peeso-cli serve --api [--users users] [--listen 0.0.0.0:8717] [--source-line when-needed|always|never] [--missed] [--accounts accounts.json] [chat's source options]   an OpenAI-compatible API for the home network; each account's memory is <users>/<account>/personal.hdc, and --source-line ends a reply that states a fact with its source; --missed also keeps the questions it can't answer
  peeso-cli report list | show <id> | delete <id>  [--personal personal.hdc] [--accounts accounts.json]   what `report this` saved; chat and serve keep it for --report-days <n> (30)
  peeso-cli think [chat's source options] | think list | think delete <id>  [--personal personal.hdc]";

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
        "serve" => serve::run(args),
        "report" => report_cmd::run(args),
        _ => memory::run(args),
    }
}

/// The answerer and the online overlay the options ask for.
fn open(o: &Opts) -> io::Result<(Answerer, PathBuf)> {
    let mut a = Answerer::open_sources(&o.sources, &o.templates, &o.personal, o.cfg)?;
    (a.knowledge.senses, a.knowledge.min_shared, a.knowledge.inherit) = (o.senses, o.min_shared, o.inherit);
    a.knowledge.fairness = o.fairness.as_ref().map(|p| fairness::Check::open_with(p, &o.personal, o.usage.clone().map_or_else(|| p.usage_table(), Ok)?)).transpose()?;
    a.knowledge.also = [(o.search != Search::Off).then_some("online"), o.conv.on.then_some("converse")].into_iter().flatten().collect();
    a.place = answer::crisis::here(o.country.as_deref());
    a.country = o.country.clone();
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
    println!("Thought about {} question(s).", web::think(&mut a, &o.personal, web.as_mut())?);
    Ok(())
}

/// `reply`, or that a backup is being made when that is why it failed. Whatever writes asks for leave
/// before it changes anything, so nothing was half done.
fn unless_paused(a: &Answerer, reply: io::Result<String>) -> io::Result<String> {
    match reply {
        Err(e) if maintenance::is_paused(&e) => Ok(a.templates.say("paused", &[])),
        r => r,
    }
}

/// The reply to a line as it is shown: the content gate, then the last gate. Whatever wrote the
/// reply, it is checked before anyone sees it.
fn shown(a: &mut Answerer, offers: &mut Offers, gate: &mut converse::Gate, line: &str) -> io::Result<String> {
    let text = offers.turn(a, line, gate);
    let mut text = unless_paused(a, text)?;
    // Meanings and facts that may not be said were already passed over; this looks at what is left.
    let marked = !gate.adult_factual() && a.knowledge.dictionaries.iter().any(|d| d.says_adult(&text));
    if marked || !gate.allowed(&text) && !gate.allowed(&a.without_names(&text)) {
        text = converse::WITHHELD.to_string();
        offers.sources.clear();
        offers.due = answer::Due::No;
    }
    Ok(a.net.guard(text))
}

/// Sense merges are logged once per session, so they can be audited.
fn log_merges(a: &Answerer, logged: &mut HashSet<String>, log: &Path) -> io::Result<()> {
    let fresh: Vec<String> = a.knowledge.merges.borrow_mut().drain(..).filter(|m| logged.insert(m.clone())).collect();
    if !fresh.is_empty() {
        let lines: Vec<String> = fresh.iter().map(|m| format!("{}\t{m}", online::today())).collect();
        lines.iter().try_for_each(|l| maintenance::append(log, l))?;
    }
    Ok(())
}

fn run_chat(args: &[String]) -> io::Result<()> {
    let o = parse(args);
    let (mut a, overlay) = open(&o)?;
    let merge_log = o.personal.with_file_name("sense-merges.log");
    // Search is off unless asked for; it writes only to the online overlay.
    let mut offers = Offers::new(&o.personal, overlay, o.search, o.missed, o.think);
    let mut logged = HashSet::new();
    reporting::prune(&o.personal, o.report_days)?;
    let mut reports = Reporting::new(&o, cite::Cite::Never, "");
    // This session, for "report this". It is never written down unless that is said.
    let mut said: Vec<Message> = Vec::new();
    let mut gate = converse::Gate::open(&o.conv, o.personal.with_file_name("converse-rejections.log"))?;
    gate.limit(&mut a);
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
        let (forgets, start) = (Reporting::forgets(&a, q), Instant::now());
        let text = if let Some(text) = reports.turn(&mut a, &said, q)? {
            offers.moved_on();
            a.net.guard(text)
        } else {
            a.take_trace();
            let mut text = shown(&mut a, &mut offers, &mut gate, q)?;
            let ms = start.elapsed().as_millis();
            if let Some(held) = reports.still_held(&a, &forgets)? {
                text = format!("{text} {held}");
            }
            let trace = a.take_trace();
            reports.keep(q, &text, trace, ms);
            text
        };
        if a.crisis_in(q).is_some() {
            said.clear();
            reports.drop_traces();
        }
        said.extend([(false, q), (true, &text)].map(|(peeso, t)| Message { peeso, text: t.to_string() }));
        // After answering: the benchmark's clock stops at the echoed question.
        if o.echo {
            println!("> {q}");
        }
        log_merges(&a, &mut logged, &merge_log)?;
        println!("{text}");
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
    fs_err::write(&out, &text)?;
    eprintln!("{} sense ranks -> {}", text.lines().filter(|l| !l.starts_with('#')).count(), out.display());
    Ok(())
}
