//! `peeso-cli audit`: what changed and when, in one place.
//!
//! Shows an update log, if a deployment writes one (`/data/logs/updates.log`: one
//! tab-separated line per event, never personal data) and,
//! when given, the personal memory's audit log (`<personal>.audit.log`: date, action, record
//! id, never the content).

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

pub const USAGE: &str = "  peeso-cli audit [--updates /data/logs/updates.log] [--personal personal.hdc] [--accounts accounts.json] [--last N]";

/// One line of the update log: time, event, from, to, detail.
#[derive(Debug, PartialEq)]
pub struct UpdateEvent {
    pub time: String,
    pub event: String,
    pub from: String,
    pub to: String,
    pub detail: String,
}

/// Parses the update log. Blank lines and `#` comments are skipped; a line with fewer than
/// five fields keeps what it has, so a torn last line is still shown.
pub fn parse_updates(text: &str) -> Vec<UpdateEvent> {
    text.lines()
        .filter(|l| !l.trim().is_empty() && !l.starts_with('#'))
        .map(|l| {
            let mut f = l.splitn(5, '\t').map(str::to_string);
            let mut next = || f.next().unwrap_or_default();
            UpdateEvent { time: next(), event: next(), from: next(), to: next(), detail: next() }
        })
        .collect()
}

/// One human-readable line per event.
pub fn describe(e: &UpdateEvent) -> String {
    let what = match e.event.as_str() {
        "update" => format!("updated {} -> {}", e.from, e.to),
        "rollback" => format!("ROLLED BACK {} -> {} (automatic)", e.from, e.to),
        "manual-rollback" => format!("rolled back by hand {} -> {}", e.from, e.to),
        "rollback-failed" => format!("ROLLBACK FAILED {} -> {}", e.from, e.to),
        "pull-failed" => format!("could not pull {}", e.to),
        "hold-released" => "automatic updates resumed".to_string(),
        other => format!("{other} {} -> {}", e.from, e.to),
    };
    if e.detail.is_empty() { format!("{}  {what}", e.time) } else { format!("{}  {what}: {}", e.time, e.detail) }
}

fn read_optional(path: &Path) -> io::Result<Option<String>> {
    match fs::read_to_string(path) {
        Ok(t) => Ok(Some(t)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

fn tail<T>(v: &[T], last: Option<usize>) -> &[T] {
    match last {
        Some(n) if n < v.len() => &v[v.len() - n..],
        _ => v,
    }
}

pub fn run(args: &[String]) -> io::Result<()> {
    let get = |flag: &str| args.iter().position(|a| a == flag).and_then(|i| args.get(i + 1)).cloned();
    let updates = PathBuf::from(get("--updates").unwrap_or_else(|| "/data/logs/updates.log".into()));
    let last = match get("--last") {
        Some(n) => Some(n.parse::<usize>().map_err(|_| io::Error::other(format!("--last {n}: not a number\nusage:\n{USAGE}")))?),
        None => None,
    };

    println!("Updates and rollbacks ({}):", updates.display());
    match read_optional(&updates)? {
        None => println!("  none logged yet"),
        Some(text) => {
            let events = parse_updates(&text);
            if events.is_empty() {
                println!("  none logged yet");
            }
            for e in tail(&events, last) {
                println!("  {}", describe(e));
            }
        }
    }

    if let Some(accounts) = get("--accounts") {
        let log = PathBuf::from(format!("{accounts}.audit.log"));
        println!("Adults-only confirmations and content levels ({}):", log.display());
        match read_optional(&log)? {
            None => println!("  none logged yet"),
            Some(text) => {
                let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
                for l in tail(&lines, last) {
                    println!("  {}", l.replace('\t', "  "));
                }
            }
        }
    }

    if let Some(personal) = get("--personal") {
        let log = PathBuf::from(format!("{personal}.audit.log"));
        println!("Personal memory changes ({}):", log.display());
        match read_optional(&log)? {
            None => println!("  none logged yet"),
            Some(text) => {
                let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
                for l in tail(&lines, last) {
                    println!("  {}", l.replace('\t', "  "));
                }
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_describes_updates_and_rollbacks() {
        let log = "# time\tevent\tfrom\tto\tdetail\n\
                   2026-12-20T01:00:00Z\tupdate\t0.2.0\t0.3.0\thealthy after 40 s\n\
                   2026-12-20T02:00:00Z\trollback\t0.3.0\t0.2.0\t0.4.0 unhealthy: no answer\n\
                   \n\
                   2026-12-20T03:00:00Z\tpull-failed\t0.2.0\t0.4.1";
        let e = parse_updates(log);
        assert_eq!(e.len(), 3);
        assert_eq!(e[1].event, "rollback");
        assert_eq!(describe(&e[0]), "2026-12-20T01:00:00Z  updated 0.2.0 -> 0.3.0: healthy after 40 s");
        assert!(describe(&e[1]).contains("ROLLED BACK 0.3.0 -> 0.2.0 (automatic): 0.4.0 unhealthy"));
        assert_eq!(describe(&e[2]), "2026-12-20T03:00:00Z  could not pull 0.4.1");
        assert_eq!(tail(&e, Some(1)).len(), 1);
        assert_eq!(tail(&e, Some(9)).len(), 3);
    }

    #[test]
    fn a_torn_line_keeps_what_it_has() {
        let e = parse_updates("2026-12-20T01:00:00Z\tupdate\t0.2.0");
        assert_eq!(e[0].to, "");
        assert_eq!(e[0].detail, "");
    }
}
