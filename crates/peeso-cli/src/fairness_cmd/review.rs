//! `peeso-cli fairness list|show|approve|reject|release`: the review of "that's not right"
//! flags and of automatic quarantines. Every action goes into `fairness.audit.log`.

use std::io;
use std::path::Path;

use fairness::review::{Flag, Flags, Reviewed, audit};

fn line(f: &Flag) -> String {
    format!("{:>4}  {}  {:<8}  {} {} {}  [{}]  reason: {}", f.id, f.date, f.status, f.from, f.relation, f.to, f.credits, f.reason)
}

pub fn run(cmd: &str, args: &[String], personal: &Path, reviewed: &Path) -> io::Result<()> {
    let mut flags = Flags::open(&Flags::path_for(personal))?;
    let mut rev = Reviewed::open(reviewed)?;
    let log = fairness::check::audit_path(reviewed);
    let today = answer::personal::today();
    let get = |flag: &str| args.iter().position(|a| a == flag).and_then(|i| args.get(i + 1)).cloned();
    let id = || args.get(1).and_then(|a| a.parse::<u64>().ok()).ok_or_else(|| io::Error::other(format!("fairness {cmd} needs a flag id")));
    match cmd {
        "list" => {
            let status = get("--status").unwrap_or_else(|| "pending".into());
            let shown: Vec<&Flag> = flags.flags.iter().filter(|f| status == "all" || f.status == status).collect();
            println!("{} {status} flag(s) in {}", shown.len(), flags.path.display());
            for f in shown {
                println!("{}", line(f));
            }
            let (q, r) = (rev.rows.iter().filter(|r| r.0 == "quarantine").count(), rev.rows.iter().filter(|r| r.0 == "release").count());
            println!("{q} reviewed quarantine(s), {r} release(s) in {}", rev.path.display());
        }
        "show" => {
            let f = flags.get(id()?).ok_or_else(|| io::Error::other("no such flag"))?;
            println!("{}", line(f));
            if let Some((q, note)) = rev.decision(&f.from, &f.relation, &f.to) {
                println!("review decision: {} ({note})", if q { "quarantined for everyone" } else { "released" });
            }
        }
        "approve" | "reject" => {
            let n = id()?;
            let note = get("--note").unwrap_or_default();
            let _leave = maintenance::writing()?;
            let status = if cmd == "approve" { "approved" } else { "rejected" };
            let f = flags.set_status(n, status)?.ok_or_else(|| io::Error::other("no such flag"))?;
            let action = if cmd == "approve" { "quarantine" } else { "release" };
            // A rejected flag that was never approved needs no shared decision.
            if cmd == "approve" || rev.decision(&f.from, &f.relation, &f.to).is_some_and(|d| d.0) {
                rev.add(&today, action, &f.from, &f.relation, &f.to, &format!("flag {n}: {} {note}", f.reason))?;
            }
            audit(&log, &today, cmd, &format!("flag {n}"))?;
            println!("flag {n} {status}: {} {} {}", f.from, f.relation, f.to);
        }
        "release" | "quarantine" => {
            let (Some(from), Some(rel), Some(to)) = (args.get(1), args.get(2), args.get(3)) else {
                return Err(io::Error::other(format!("fairness {cmd} <from> <Relation> <to> [--note text]")));
            };
            if storage_mmap::Relation::from_name(rel).is_none() {
                return Err(io::Error::other(format!("unknown relation {rel}")));
            }
            let _leave = maintenance::writing()?;
            rev.add(&today, cmd, from, rel, to, &get("--note").unwrap_or_default())?;
            audit(&log, &today, cmd, &format!("{from} {rel} {to}"))?;
            println!("{cmd}d: {from} {rel} {to}");
        }
        _ => unreachable!(),
    }
    Ok(())
}
