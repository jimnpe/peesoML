//! The reports of one account, in its own folder.

use std::fs::{self, DirBuilder, OpenOptions};
use std::hash::{BuildHasher, RandomState};
use std::io::{self, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::PathBuf;

use understand::calendar::Date;
use understand::text::words;

use crate::Report;

/// Words that say nothing of what a fact is about.
const SMALL: &[&str] = &["a", "an", "the", "my", "your", "our", "his", "her", "their", "its", "i", "you", "he", "she", "it", "we", "they", "me", "is", "are", "am", "was", "were", "be", "been", "has", "have", "had", "do", "does", "did", "in", "on", "at", "of", "to", "for", "with", "and", "or", "that", "this", "what", "where", "when", "who", "how", "about", "everything", "called", "named"];

/// A report in a list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub id: String,
    pub date: Date,
    pub account: String,
    pub messages: String,
    pub note: String,
    path: PathBuf,
}

pub struct Store {
    dir: PathBuf,
}

fn field<'a>(text: &'a str, name: &str) -> &'a str {
    text.lines().take_while(|l| !l.starts_with("## ")).find_map(|l| l.strip_prefix("- ")?.strip_prefix(name)?.strip_prefix(": ")).unwrap_or("")
}

/// The words of a text that say something, without a plural or verb "s".
fn telling(text: &str) -> Vec<String> {
    let stem = |w: String| if w.len() > 3 { w.trim_end_matches('s').to_string() } else { w };
    words(text).into_iter().filter(|w| !SMALL.contains(&w.as_str())).map(stem).collect()
}

impl Store {
    /// The folder is made with the first report.
    pub fn new(dir: PathBuf) -> Self {
        Self { dir }
    }

    /// Newest first. Files that aren't named like a report are left alone.
    pub fn list(&self) -> io::Result<Vec<Entry>> {
        let files = match fs::read_dir(&self.dir) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            f => f?,
        };
        let mut out = Vec::new();
        for f in files {
            let path = f?.path();
            let name = path.file_stem().and_then(|n| n.to_str()).unwrap_or("");
            let Some((date, id)) = name.rsplit_once('-').and_then(|(d, id)| Some((Date::parse(d)?, id.to_string()))) else { continue };
            if path.extension().is_none_or(|e| e != "md") || !is_id(&id) {
                continue;
            }
            let text = fs::read_to_string(&path)?;
            let get = |n: &str| Some(field(&text, n)).filter(|v| *v != "none").unwrap_or("").to_string();
            out.push(Entry { id, date, account: get("Account"), messages: get("Messages"), note: get("Note"), path });
        }
        out.sort_by(|a, b| (b.date, &b.id).cmp(&(a.date, &a.id)));
        Ok(out)
    }

    fn entry(&self, id: &str) -> io::Result<Option<Entry>> {
        Ok(self.list()?.into_iter().find(|e| e.id.eq_ignore_ascii_case(id)))
    }

    /// Saves a new report and returns its id.
    pub fn save(&self, report: &Report) -> io::Result<String> {
        let taken = self.list()?;
        let id = loop {
            let id = format!("{:04x}", RandomState::new().hash_one(0) as u16);
            if !taken.iter().any(|e| e.id == id) {
                break id;
            }
        };
        self.put(report, &id)?;
        Ok(id)
    }

    /// Writes the report with this id again.
    pub fn put(&self, report: &Report, id: &str) -> io::Result<()> {
        let _leave = maintenance::writing()?;
        DirBuilder::new().recursive(true).mode(0o700).create(&self.dir)?;
        let path = self.entry(id)?.map_or_else(|| self.dir.join(format!("{}-{id}.md", report.made.date)), |e| e.path);
        let tmp = path.with_extension("tmp");
        let mut f = OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&tmp)?;
        f.write_all(report.markdown(id).as_bytes())?;
        f.sync_all()?;
        fs::rename(tmp, path)
    }

    pub fn read(&self, id: &str) -> io::Result<Option<String>> {
        self.entry(id)?.map(|e| fs::read_to_string(e.path)).transpose()
    }

    /// Whether there was one to delete.
    pub fn delete(&self, id: &str) -> io::Result<bool> {
        let _leave = maintenance::writing()?;
        self.entry(id)?.map_or(Ok(false), |e| fs::remove_file(e.path).map(|()| true))
    }

    /// Deletes what is older than `days` (0 keeps everything) and returns the ids.
    pub fn prune(&self, today: Date, days: u32) -> io::Result<Vec<String>> {
        let old: Vec<Entry> = self.list()?.into_iter().filter(|e| days > 0 && today.days() - e.date.days() > i64::from(days)).collect();
        if old.is_empty() {
            return Ok(Vec::new());
        }
        let _leave = maintenance::writing()?;
        for e in &old {
            fs::remove_file(&e.path)?;
        }
        Ok(old.into_iter().map(|e| e.id).collect())
    }

    /// The reports with a line that has every telling word of one of these facts.
    pub fn holding(&self, facts: &[&str]) -> io::Result<Vec<String>> {
        let facts: Vec<Vec<String>> = facts.iter().map(|f| telling(f)).filter(|f| !f.is_empty()).collect();
        let mut out = Vec::new();
        for e in self.list()? {
            let lines: Vec<Vec<String>> = fs::read_to_string(&e.path)?.lines().map(telling).collect();
            if facts.iter().any(|f| lines.iter().any(|l| f.iter().all(|w| l.contains(w)))) {
                out.push(e.id);
            }
        }
        Ok(out)
    }
}

/// Four hexadecimal digits: "7f3a".
pub fn is_id(s: &str) -> bool {
    s.len() == 4 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    use super::*;
    use crate::tests::report;

    fn store(name: &str) -> Store {
        let dir = std::env::temp_dir().join(format!("peeso_reports_{name}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        Store::new(dir.join("reports"))
    }

    #[test]
    fn saves_lists_reads_and_deletes() {
        let s = store("all");
        assert!(s.list().unwrap().is_empty() && !s.dir.exists());
        let id = s.save(&report(&["my sister lives in Oslo", "I see."])).unwrap();
        let e = &s.list().unwrap()[0];
        assert!(is_id(&id) && e.id == id && e.account == "ann" && e.messages == "2" && e.note == "it got the date wrong");
        assert_eq!(e.path.file_name().unwrap().to_str().unwrap(), format!("2030-05-17-{id}.md"));
        let mode = |p: &std::path::Path| fs::metadata(p).unwrap().permissions().mode() & 0o777;
        assert_eq!((mode(&s.dir), mode(&e.path)), (0o700, 0o600));
        assert_eq!(s.holding(&["where my sister lives"]).unwrap(), std::slice::from_ref(&id));
        assert!(s.holding(&["my brother lives in Oslo", "the", ""]).unwrap().is_empty());
        assert!(s.read(&id).unwrap().unwrap().contains("Oslo") && s.read("zzzz").unwrap().is_none());
        assert!(s.delete(&id).unwrap() && !s.delete(&id).unwrap());
    }

    #[test]
    fn deletes_what_is_too_old_and_nothing_else() {
        let s = store("old");
        s.save(&report(&["a", "b"])).unwrap();
        fs::write(s.dir.join("notes.md"), "mine").unwrap();
        let day = |d: &str| Date::parse(d).unwrap();
        assert!(s.prune(day("2030-06-16"), 30).unwrap().is_empty() && s.prune(day("2031-06-16"), 0).unwrap().is_empty());
        assert_eq!(s.prune(day("2030-06-17"), 30).unwrap().len(), 1);
        assert!(s.dir.join("notes.md").exists());
        let _ = fs::remove_dir_all(s.dir.parent().unwrap());
    }
}
