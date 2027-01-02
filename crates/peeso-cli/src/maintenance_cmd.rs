//! `peeso-cli maintenance`: a pause for backups (crate `maintenance`), and what every other command does
//! about one.

use std::io;
use std::path::{Path, PathBuf};
use std::process;
use std::time::Duration;

use maintenance::{Ended, Outcome, State};
use understand::missed::Log;

pub const USAGE: &str = "  peeso-cli maintenance flush [--for 15m] [folder or file]... | resume [id] | status   for backups: finishes writing, brings the folders (users, accounts.json) to disk and pauses writes until `resume`, or for 15 minutes at most; flush prints the pause's id, and resume fails when the pause was over before (then the copy may be bad)";

const LENGTH: Duration = Duration::from_secs(15 * 60);
/// A forgotten pause must not last for days.
const LONGEST: Duration = Duration::from_secs(24 * 60 * 60);

/// The state folder: `PEESO_MAINTENANCE` (empty: none), else next to the accounts file.
pub fn watch(args: &[String]) {
    let dir = std::env::var("PEESO_MAINTENANCE").unwrap_or_else(|_| {
        let accounts = args.iter().position(|a| a == "--accounts").and_then(|i| args.get(i + 1));
        format!("{}.maintenance", accounts.map_or("accounts.json", String::as_str))
    });
    maintenance::watch(Some(dir).filter(|d| !d.is_empty()).map(PathBuf::from));
    if args.get(1).is_none_or(|a| a != "maintenance") {
        settle();
    }
}

fn missed(personal: &Path, line: &str) -> io::Result<()> {
    let mut f = line.splitn(3, '\t');
    let (Some(date), Some(guess), Some(question)) = (f.next(), f.next(), f.next()) else { return Ok(()) };
    Log::open(personal)?.add(question, guess, date)
}

/// Writes down that a pause ran out, and puts what was held in its place. What fails is tried again
/// next time, and stays held.
pub fn settle() {
    if let Err(e) = maintenance::tick().and_then(|()| maintenance::apply_held(&missed)).or_else(|e| if maintenance::is_paused(&e) { Ok(()) } else { Err(e) }) {
        eprintln!("(what was held during a backup can't be written yet: {e})");
    }
}

/// "15m", "90s", "2h" or "15" (minutes).
fn length(s: &str) -> Option<Duration> {
    let (n, unit) = s.split_at(s.find(|c: char| !c.is_ascii_digit()).unwrap_or(s.len()));
    let unit = match unit {
        "" | "m" => 60,
        "s" => 1,
        "h" => 3600,
        _ => return None,
    };
    let d = Duration::from_secs(n.parse::<u64>().ok()?.checked_mul(unit)?);
    (!d.is_zero() && d <= LONGEST).then_some(d)
}

fn die(msg: &str) -> ! {
    eprintln!("{msg}\nusage:\n{USAGE}");
    process::exit(2)
}

fn flush(state: &State, args: &[String]) -> io::Result<()> {
    let (mut long, mut roots, mut it) = (LENGTH, Vec::new(), args.iter());
    while let Some(a) = it.next() {
        match a.as_str() {
            "--for" => long = it.next().and_then(|v| length(v)).unwrap_or_else(|| die("--for takes a time of at most a day, such as 15m, 90s or 2h")),
            // Which file this is was read by `watch`.
            "--accounts" => drop(it.next()),
            f if f.starts_with("--") => die(&format!("Unknown option: {f}")),
            f => roots.push(PathBuf::from(f)),
        }
    }
    if roots.is_empty() {
        roots = ["users", "accounts.json", "accounts.json.audit.log", "accounts.json.api.log"].map(PathBuf::from).to_vec();
    } else if let Some(r) = roots.iter().find(|r| !r.exists()) {
        return Err(io::Error::new(io::ErrorKind::NotFound, format!("there is no {}", r.display())));
    }
    settle();
    let p = state.flush(long, &roots)?;
    // Only the id on the standard output, for a script to pass to `resume`.
    println!("{}", p.id);
    eprintln!("Paused. Make the copy now, then run `maintenance resume {}`. Without it, writes go on at {}.", p.id, p.end());
    Ok(())
}

fn resume(state: &State, id: Option<&String>) -> io::Result<()> {
    let found = state.resume(id.map(String::as_str))?;
    settle();
    let bad = |why: String| Err(io::Error::other(format!("{why} The copy may be bad: make a new one")));
    match found {
        Outcome::Held(_) => {
            eprintln!("Writes go on. Nothing changed since the flush, so the copy is good if it was complete by now.");
            Ok(())
        }
        Outcome::Over(p, Ended::RanOut) => bad(format!("The pause ran out at {}, before this resume.", p.end())),
        Outcome::Over(_, Ended::Early) => bad("The pause was ended early, because something had to be deleted at once.".into()),
        Outcome::Other(p) => bad(format!("That pause is over; the one now ({}) belongs to another backup and goes on.", p.id)),
        Outcome::None => bad("Nothing was paused.".into()),
    }
}

pub fn run(args: &[String]) -> io::Result<()> {
    let Some(state) = maintenance::here() else { die("PEESO_MAINTENANCE is empty, so writes can't be paused") };
    match args.first().map(String::as_str) {
        Some("flush") => flush(&state, &args[1..]),
        Some("resume") => resume(&state, args.get(1).filter(|a| !a.starts_with("--"))),
        Some("status") => {
            settle();
            match state.active() {
                Some(p) => println!("Paused for a backup ({}), until {} at the latest.", p.id, p.end()),
                None => println!("Not paused."),
            }
            Ok(())
        }
        _ => die("maintenance flush, resume or status"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lengths() {
        let secs = |s: &str| length(s).map(|d| d.as_secs());
        assert_eq!(["15", "15m", "90s", "2h", "24h"].map(secs), [Some(900), Some(900), Some(90), Some(7200), Some(86_400)]);
        assert_eq!(["", "0", "m", "25h", "-5", "5d", "1.5h"].map(secs), [None; 7]);
    }
}
