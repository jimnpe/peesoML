//! "That's not right" flags and their review.
//!
//! - `<personal>.flags`: the user's flags (`id<TAB>date<TAB>status<TAB>from<TAB>relation<TAB>to<TAB>credits<TAB>reason`).
//!   A flagged fact is quarantined for that user at once (status `pending`); `approve` keeps it
//!   out for everyone, `reject` shows it again.
//! - `fairness.reviewed.tsv`: shared review decisions (`action<TAB>date<TAB>from<TAB>relation<TAB>to<TAB>note`),
//!   `quarantine` (an approved flag) or `release` (an automatic quarantine judged wrong).
//! - `fairness.audit.log`: date, action and the flag id or fact, for every action. Shared base
//!   images are never edited: these files are read beside them.

use fs_err::{self as fs, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq)]
pub struct Flag {
    pub id: u64,
    pub date: String,
    pub status: String,
    pub from: String,
    pub relation: String,
    pub to: String,
    pub credits: String,
    pub reason: String,
}

fn clean(s: &str) -> String {
    s.replace(['\t', '\n', '\r'], " ")
}

fn key(from: &str, relation: &str, to: &str) -> (String, String, String) {
    (from.to_lowercase(), relation.to_string(), to.to_lowercase())
}

/// The audit trail line: `date<TAB>action<TAB>what`.
pub fn audit(log: &Path, date: &str, action: &str, what: &str) -> io::Result<()> {
    let _leave = maintenance::writing()?;
    let mut f = OpenOptions::new().create(true).append(true).open(log)?;
    writeln!(f, "{date}\t{action}\t{}", clean(what))
}

#[derive(Clone, Debug, Default)]
pub struct Flags {
    pub path: PathBuf,
    pub flags: Vec<Flag>,
}

impl Flags {
    pub fn path_for(personal: &Path) -> PathBuf {
        PathBuf::from(format!("{}.flags", personal.display()))
    }

    pub fn open(path: &Path) -> io::Result<Self> {
        let text = match fs::read_to_string(path) {
            Ok(t) => t,
            Err(e) if e.kind() == io::ErrorKind::NotFound => String::new(),
            Err(e) => return Err(e),
        };
        let flags = text
            .lines()
            .filter_map(|l| {
                let c: Vec<&str> = l.split('\t').collect();
                (c.len() >= 8).then(|| Flag { id: c[0].parse().unwrap_or(0), date: c[1].into(), status: c[2].into(), from: c[3].into(), relation: c[4].into(), to: c[5].into(), credits: c[6].into(), reason: c[7].into() })
            })
            .collect();
        Ok(Self { path: path.to_path_buf(), flags })
    }

    fn save(&self) -> io::Result<()> {
        let mut s = String::new();
        for f in &self.flags {
            s.push_str(&format!("{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\n", f.id, f.date, f.status, clean(&f.from), f.relation, clean(&f.to), clean(&f.credits), clean(&f.reason)));
        }
        let tmp = self.path.with_extension("flags.tmp");
        fs::write(&tmp, s)?;
        fs::rename(tmp, &self.path)
    }

    /// Flags a fact (pending review); an open flag on the same fact is not repeated.
    pub fn add(&mut self, date: &str, from: &str, relation: &str, to: &str, credits: &str, reason: &str) -> io::Result<u64> {
        if let Some(f) = self.flags.iter().find(|f| f.status == "pending" && key(&f.from, &f.relation, &f.to) == key(from, relation, to)) {
            return Ok(f.id);
        }
        let _leave = maintenance::writing()?;
        let id = self.flags.iter().map(|f| f.id).max().unwrap_or(0) + 1;
        let reason = if reason.trim().is_empty() { "no reason given".to_string() } else { reason.trim().to_string() };
        self.flags.push(Flag { id, date: date.into(), status: "pending".into(), from: from.into(), relation: relation.into(), to: to.into(), credits: credits.into(), reason });
        self.save()?;
        Ok(id)
    }

    pub fn get(&self, id: u64) -> Option<&Flag> {
        self.flags.iter().find(|f| f.id == id)
    }

    pub fn set_status(&mut self, id: u64, status: &str) -> io::Result<Option<Flag>> {
        let _leave = maintenance::writing()?;
        let Some(f) = self.flags.iter_mut().find(|f| f.id == id) else { return Ok(None) };
        f.status = status.into();
        let f = f.clone();
        self.save()?;
        Ok(Some(f))
    }

    /// The open (pending or approved) flag on this fact, if any.
    pub fn flagged(&self, from: &str, relation: &str, to: &str) -> Option<&Flag> {
        let k = key(from, relation, to);
        self.flags.iter().find(|f| f.status != "rejected" && key(&f.from, &f.relation, &f.to) == k)
    }
}

#[derive(Clone, Debug, Default)]
pub struct Reviewed {
    pub path: PathBuf,
    /// (action, from, relation, to, note), in order; the last decision on a fact wins.
    pub rows: Vec<(String, String, String, String, String)>,
}

impl Reviewed {
    pub fn open(path: &Path) -> io::Result<Self> {
        let text = match fs::read_to_string(path) {
            Ok(t) => t,
            Err(e) if e.kind() == io::ErrorKind::NotFound => String::new(),
            Err(e) => return Err(e),
        };
        let rows = text
            .lines()
            .filter(|l| !l.starts_with('#'))
            .filter_map(|l| {
                let c: Vec<&str> = l.split('\t').collect();
                (c.len() >= 6).then(|| (c[0].to_string(), c[2].to_string(), c[3].to_string(), c[4].to_string(), c[5].to_string()))
            })
            .collect();
        Ok(Self { path: path.to_path_buf(), rows })
    }

    pub fn add(&mut self, date: &str, action: &str, from: &str, relation: &str, to: &str, note: &str) -> io::Result<()> {
        let _leave = maintenance::writing()?;
        let new = !self.path.exists();
        let mut f = OpenOptions::new().create(true).append(true).open(&self.path)?;
        if new {
            writeln!(f, "# peesoML fairness review decisions: action<TAB>date<TAB>from<TAB>relation<TAB>to<TAB>note (quarantine = kept out for everyone, release = shown again)")?;
        }
        writeln!(f, "{action}\t{date}\t{}\t{relation}\t{}\t{}", clean(from), clean(to), clean(note))?;
        self.rows.push((action.into(), from.into(), relation.into(), to.into(), note.into()));
        Ok(())
    }

    /// The last decision on this fact: `Some(true)` quarantined, `Some(false)` released.
    pub fn decision(&self, from: &str, relation: &str, to: &str) -> Option<(bool, &str)> {
        let k = key(from, relation, to);
        self.rows.iter().rev().find(|r| key(&r.1, &r.2, &r.3) == k).map(|r| (r.0 == "quarantine", r.4.as_str()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flag_review_and_decisions() {
        let dir = std::env::temp_dir().join(format!("peeso_fair_review_{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let mut f = Flags::open(&dir.join("p.hdc.flags")).unwrap();
        let id = f.add("2026-12-21", "Foo", "IsA", "bar", "ConceptNet 5.7", "").unwrap();
        assert_eq!(f.add("2026-12-21", "foo", "IsA", "Bar", "x", "again").unwrap(), id);
        assert!(f.flagged("foo", "IsA", "bar").is_some());
        f.set_status(id, "rejected").unwrap();
        assert!(Flags::open(&f.path).unwrap().flagged("foo", "IsA", "bar").is_none());
        let mut r = Reviewed::open(&dir.join("rev.tsv")).unwrap();
        r.add("2026-12-21", "quarantine", "foo", "IsA", "bar", "flag 1").unwrap();
        r.add("2026-12-22", "release", "foo", "IsA", "bar", "fine").unwrap();
        assert_eq!(Reviewed::open(&r.path).unwrap().decision("FOO", "IsA", "bar"), Some((false, "fine")));
        fs::remove_dir_all(dir).unwrap();
    }
}
