//! `peeso-cli missed` and `peeso-cli think`: the two lists of questions chat couldn't answer.
//!
//!   missed list [open|labelled|ignored]     every question, or those with one status
//!   missed label <id> <type> [key words]    what it asked: what, used-for, where, effects, causes,
//!                                           opposite, property, common, what-if, why, talk, other
//!   missed ignore <id>                      not something peesoML should answer
//!   missed delete <id>                      remove it for good
//!   missed export                           the labelled ones, as lines for the dev list
//!
//!   alias list | alias delete <word>        words confirmed after "Did you mean …?"
//!
//!   think [source options]                  think about the waiting questions now (for a nightly
//!                                           job); chat reports the outcome next time
//!   think list | think delete <id>          see or remove what is queued
//!
//! `--personal <path>` (default `personal.hdc`) picks the store.

use std::io;
use std::path::{Path, PathBuf};

use understand::missed::{Log, Missed};
use understand::thoughts::Queue;

const TYPES: [&str; 12] = ["what", "used-for", "where", "effects", "causes", "opposite", "property", "common", "what-if", "why", "talk", "other"];

fn bad(m: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, m.into())
}

/// Splits `--personal <path>` off the arguments.
fn personal(args: &[String]) -> io::Result<(PathBuf, Vec<&str>)> {
    let (mut path, mut rest) = (PathBuf::from("personal.hdc"), Vec::new());
    let mut it = args.iter();
    while let Some(a) = it.next() {
        if a == "--personal" {
            path = PathBuf::from(it.next().ok_or_else(|| bad("--personal needs a path"))?);
        } else {
            rest.push(a.as_str());
        }
    }
    Ok((path, rest))
}

fn id(arg: Option<&&str>) -> io::Result<u32> {
    arg.and_then(|a| a.trim_start_matches('#').parse().ok()).ok_or_else(|| bad("give the number of a question (see `list`)"))
}

fn show(m: &Missed) {
    let label = if m.label.is_empty() { String::new() } else { format!("; labelled {} [{}]", m.label, m.words) };
    println!("#{} {}\n    {}, asked {} time(s) since {}; taken for: {}{label}", m.id, m.question, m.status, m.times, m.date, m.guess);
}

pub fn missed(args: &[String]) -> io::Result<()> {
    let (path, rest) = personal(args)?;
    let mut log = Log::open(&path)?;
    match rest.first().copied().unwrap_or("list") {
        "list" => {
            let status = rest.get(1).copied();
            let items: Vec<&Missed> = log.items.iter().filter(|m| status.is_none_or(|s| m.status == s)).collect();
            if items.is_empty() {
                println!("No missed questions.");
            }
            items.into_iter().for_each(show);
        }
        "label" => {
            let kind = rest.get(2).copied().filter(|k| TYPES.contains(k)).ok_or_else(|| bad(format!("give a question type: {}", TYPES.join(", "))))?;
            show(log.label(id(rest.get(1))?, kind, &rest[3..].join(" "))?);
        }
        "ignore" => show(log.ignore(id(rest.get(1))?)?),
        "delete" => {
            let n = id(rest.get(1))?;
            log.delete(n)?;
            println!("Deleted question {n}.");
        }
        "export" => {
            for m in log.items.iter().filter(|m| m.status == "labelled") {
                println!("{}\t{}\t{}", m.label, m.question, m.words);
            }
        }
        other => return Err(bad(format!("unknown missed command {other} (list, label, ignore, delete, export)"))),
    }
    Ok(())
}

/// `alias list` and `alias delete <word>`: words confirmed after "Did you mean …?".
pub fn alias(args: &[String]) -> io::Result<()> {
    let (path, rest) = personal(args)?;
    let mut all = answer::alias::Aliases::open(&path)?;
    match rest.first().copied().unwrap_or("list") {
        "list" if all.items.is_empty() => println!("No confirmed words."),
        "list" => all.items.iter().for_each(|a| println!("{} means {} (confirmed on {})", a.said, a.meant, a.date)),
        "delete" if rest.len() > 1 => {
            let said = rest[1..].join(" ");
            let gone = all.delete(&said)?;
            println!("{}", if gone { format!("Deleted {said}.") } else { format!("No confirmed word {said}.") });
        }
        _ => return Err(bad("use `alias list` or `alias delete <word>`")),
    }
    Ok(())
}

/// `think list` and `think delete`; false when the arguments ask to think.
pub fn queue(args: &[String]) -> io::Result<bool> {
    if !matches!(args.first().map(String::as_str), Some("list" | "delete")) {
        return Ok(false);
    }
    let (path, rest) = personal(args)?;
    list_or_delete(&path, &rest)?;
    Ok(true)
}

fn list_or_delete(path: &Path, rest: &[&str]) -> io::Result<()> {
    let mut queue = Queue::open(path)?;
    if rest[0] == "delete" {
        let n = id(rest.get(1))?;
        queue.delete(n)?;
        println!("Deleted question {n}.");
        return Ok(());
    }
    if queue.items.is_empty() {
        println!("Nothing to think about.");
    }
    for t in &queue.items {
        println!("#{} {}\n    asked on {}; {}{}", t.id, t.question, t.date, t.status.name(), if t.search { "; may be looked up" } else { "" });
    }
    Ok(())
}
