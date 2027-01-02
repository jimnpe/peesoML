//! The facts read online inside `peeso-cli memory`: listed with the other records, and shown,
//! edited, deleted or approved by their `o<id>`. Every change rebuilds `online.hdc` and is
//! logged (date, action, id).

use std::io;
use std::path::Path;

use online::store::Store;

fn bad(m: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, m.to_string())
}

/// Is this a command on an online fact (`show o3`, `approve o3`, …)?
pub fn handles(cmd: &str, arg: Option<&String>) -> bool {
    cmd == "approve" || (matches!(cmd, "show" | "edit" | "delete") && arg.is_some_and(|a| a.starts_with('o')))
}

/// Lists the online facts (those containing every word of `filter`, when given).
pub fn list(image: &Path, filter: Option<&str>) -> io::Result<()> {
    if !Store::records_path(image).exists() {
        return Ok(());
    }
    let s = Store::open(image)?;
    let words: Vec<String> = filter.map(|f| f.to_lowercase().split_whitespace().map(str::to_string).collect()).unwrap_or_default();
    for r in &s.records {
        let line = s.describe(r);
        if words.iter().all(|w| line.to_lowercase().contains(w)) {
            println!("{line}");
        }
    }
    Ok(())
}

pub fn run(image: &Path, rest: &[String]) -> io::Result<()> {
    let id: u32 = rest.get(1).and_then(|a| a.trim_start_matches('o').parse().ok()).ok_or_else(|| bad("give an online fact id (o1, o2, … from `memory list`)"))?;
    let mut s = Store::open(image)?;
    let missing = || bad(&format!("no online fact o{id}"));
    match rest[0].as_str() {
        "show" => println!("{}", s.describe(s.get(id).ok_or_else(missing)?)),
        "approve" => {
            if !s.approve(id) {
                return Err(missing());
            }
            let _leave = maintenance::writing()?;
            s.save()?;
            s.log("approve", id)?;
            println!("{}", s.describe(s.get(id).ok_or_else(missing)?));
        }
        "edit" => {
            let change = rest[2..].join(" ");
            let (field, value) = change.split_once('=').ok_or_else(|| bad("write the change as field=value (from, relation, to)"))?;
            s.edit(id, field.trim(), value.trim()).map_err(|e| bad(&e))?;
            let _leave = maintenance::writing()?;
            s.save()?;
            s.log("edit", id)?;
            println!("{}", s.describe(s.get(id).ok_or_else(missing)?));
        }
        "delete" => {
            let r = s.delete(id).ok_or_else(missing)?;
            let _leave = maintenance::writing()?;
            s.save()?;
            s.log("delete", id)?;
            println!("Deleted online fact o{}: {} {} {}", r.id, r.from, r.relation.name(), r.to);
        }
        _ => return Err(bad("show, edit, delete or approve")),
    }
    Ok(())
}
