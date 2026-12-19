//! `peeso-cli memory`: everything the answerer knows about the user, with where it came from.
//!
//!   memory list                       every record
//!   memory search <text>              records containing every word of <text>
//!   memory show <id>                  one record, every field
//!   memory edit <id> <field>=<value>  change subject, relation, slot, value or sentence
//!   memory delete <id>                remove the record and its bridge for good (logged)
//!
//!   memory approve o<id>              trust a fact read online
//!
//! `--personal <path>` (default `personal.hdc`) picks the store; facts read online
//! (`--online <path>`, default `online.hdc`) are listed too, with ids `o1`, `o2`, … that
//! show, edit, delete and approve take.

use std::io;
use std::path::PathBuf;

use answer::Personal;
use answer::personal::Record;

fn short(r: &Record) -> String {
    format!("#{} [{}] {}\n    from: {}", r.id, r.slot, r.sentence, Personal::origin(r))
}

fn full(r: &Record) -> String {
    format!(
        "record {}\n  sentence: {}\n  subject:  {}\n  relation: {}\n  slot:     {}\n  value:    {}\n  date:     {}\n  source:   {}",
        r.id, r.sentence, r.subject, r.relation, r.slot, r.value, r.date, r.source
    )
}

fn bad(m: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, m.to_string())
}

fn id(arg: Option<&String>) -> io::Result<u32> {
    arg.and_then(|a| a.trim_start_matches('#').parse().ok()).ok_or_else(|| bad("give a record id (a number from `memory list`)"))
}

pub fn run(args: &[String]) -> io::Result<()> {
    let mut path = PathBuf::from("personal.hdc");
    let mut online = PathBuf::from("online.hdc");
    let mut rest = Vec::new();
    let mut i = 0;
    while i < args.len() {
        if args[i] == "--personal" || args[i] == "--online" {
            let v = PathBuf::from(args.get(i + 1).ok_or_else(|| bad("--personal and --online need a path"))?);
            if args[i] == "--personal" { path = v } else { online = v }
            i += 2;
        } else {
            rest.push(args[i].clone());
            i += 1;
        }
    }
    let cmd = rest.first().map(String::as_str).unwrap_or("list");
    if super::memory_online::handles(cmd, rest.get(1)) {
        return super::memory_online::run(&online, &rest);
    }
    let mut p = Personal::open(&path)?;
    match cmd {
        "list" => {
            if p.records.is_empty() {
                println!("Nothing remembered.");
            }
            for r in &p.records {
                println!("{}", short(r));
            }
            super::memory_online::list(&online, None)?;
        }
        "search" => {
            let text = rest[1..].join(" ");
            let hits = p.search(&text);
            if hits.is_empty() {
                println!("No record contains \"{text}\".");
            }
            for r in hits {
                println!("{}", short(r));
            }
            super::memory_online::list(&online, Some(&text))?;
        }
        "show" => {
            let n = id(rest.get(1))?;
            println!("{}", full(p.get(n).ok_or_else(|| bad(&format!("no record {n}")))?));
        }
        "edit" => {
            let n = id(rest.get(1))?;
            let change = rest[2..].join(" ");
            let (field, value) = change.split_once('=').ok_or_else(|| bad("write the change as field=value"))?;
            p.edit(n, field.trim(), value.trim())?;
            println!("{}", full(p.get(n).expect("just edited")));
        }
        "delete" => {
            let r = p.delete(id(rest.get(1))?, "delete")?;
            println!("Deleted record {}: {}", r.id, r.sentence);
        }
        other => return Err(bad(&format!("unknown memory command {other} (list, search, show, edit, delete, approve)"))),
    }
    Ok(())
}
