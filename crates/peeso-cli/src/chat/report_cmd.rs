//! `peeso-cli report`: the reports of bad replies made with "report this".
//!
//!   report list | show <id> | delete <id>
//!
//! `--personal <path>` (default `personal.hdc`) says whose. A report made by an account is only
//! opened with that account's API key (`PEESO_KEY`, or asked for), so being an admin isn't
//! enough. Whoever can read the machine's disk can still read the file itself.

use std::io;
use std::path::{Path, PathBuf};

use content::accounts::Store as Accounts;
use reports::{Entry, Store};

use super::reporting::{folder, log};

fn bad(m: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, m.into())
}

/// The account whose key was given.
fn holder(accounts: &Path) -> io::Result<String> {
    let key = match std::env::var("PEESO_KEY") {
        Ok(k) => k,
        Err(_) => {
            eprintln!("These reports belong to an account. Its API key:");
            let mut line = String::new();
            io::stdin().read_line(&mut line)?;
            line
        }
    };
    Accounts::open(accounts)?.key(key.trim()).map(|k| k.account.clone()).ok_or_else(|| bad("that is not a valid API key"))
}

pub fn run(args: &[String]) -> io::Result<()> {
    let (mut personal, mut accounts, mut rest) = (PathBuf::from("personal.hdc"), PathBuf::from("accounts.json"), Vec::new());
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let mut path = || it.next().map(PathBuf::from).ok_or_else(|| bad(format!("{a} needs a path")));
        match a.as_str() {
            "--personal" => personal = path()?,
            "--accounts" => accounts = path()?,
            _ => rest.push(a.as_str()),
        }
    }
    let store = Store::new(folder(&personal));
    let mut all = store.list()?;
    if all.iter().any(|e| !e.account.is_empty()) {
        let who = holder(&accounts)?;
        all.retain(|e| e.account == who);
        if all.is_empty() {
            return Err(bad("these reports belong to another account"));
        }
    }
    let one = |id: Option<&&str>| -> io::Result<&Entry> {
        let id = id.ok_or_else(|| bad("give the id of a report (see `report list`)"))?;
        all.iter().find(|e| e.id.eq_ignore_ascii_case(id.trim_start_matches('#'))).ok_or_else(|| bad(format!("no report {id}")))
    };
    match rest.first().copied().unwrap_or("list") {
        "list" if all.is_empty() => println!("No reports."),
        "list" => {
            for e in &all {
                println!("{}  {}  messages: {}{}", e.id, e.date, e.messages, if e.note.is_empty() { String::new() } else { format!("  note: {}", e.note) });
            }
        }
        "show" => print!("{}", store.read(&one(rest.get(1))?.id)?.unwrap_or_default()),
        "delete" => {
            let id = &one(rest.get(1))?.id;
            store.delete(id)?;
            log(&personal, "report-deleted", id)?;
            println!("Deleted report {id}.");
        }
        other => return Err(bad(format!("unknown report command {other} (list, show, delete)"))),
    }
    Ok(())
}
