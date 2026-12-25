//! What has to be written but may not be yet: kept in `<state folder>/held/`, one file for each
//! place it belongs to. The first line names the kind and the place, the others are the lines.

use std::ffi::OsStr;
use std::fs::{self, DirBuilder, File, OpenOptions};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::{self, Write};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::Path;

use crate::state::State;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    /// A line for the end of a log.
    Line,
    /// A question for a list of missed ones; the place is the memory it belongs to.
    Missed,
}

/// Adds the line at the end of the file, in one write.
pub fn add(path: &Path, line: &str) -> io::Result<()> {
    OpenOptions::new().create(true).append(true).open(path)?.write_all(format!("{line}\n").as_bytes())
}

impl State {
    fn keeper(&self) -> io::Result<File> {
        DirBuilder::new().recursive(true).mode(0o700).create(self.dir.join("held"))?;
        let f = OpenOptions::new().create(true).append(true).open(self.dir.join("held.lock"))?;
        f.lock()?;
        Ok(f)
    }

    pub(crate) fn hold(&self, kind: Kind, path: &Path, line: &str) -> io::Result<()> {
        let path = std::path::absolute(path)?;
        let _keeper = self.keeper()?;
        let mut h = DefaultHasher::new();
        (kind, &path).hash(&mut h);
        let file = self.dir.join("held").join(format!("{:016x}", h.finish()));
        let new = !file.exists();
        let mut f = OpenOptions::new().create(true).append(true).mode(0o600).open(file)?;
        let mut text = Vec::new();
        if new {
            text.extend_from_slice(if kind == Kind::Line { b"line\t" } else { b"missed\t" });
            text.extend_from_slice(path.as_os_str().as_bytes());
            text.push(b'\n');
        }
        text.extend_from_slice(line.replace('\n', " ").as_bytes());
        text.push(b'\n');
        f.write_all(&text)?;
        f.sync_data()
    }

    pub(crate) fn apply_held(&self, missed: &dyn Fn(&Path, &str) -> io::Result<()>) -> io::Result<()> {
        let dir = self.dir.join("held");
        // Mostly there is nothing, and this is asked every second.
        if !fs::read_dir(&dir).is_ok_and(|mut d| d.next().is_some()) || self.active().is_some() {
            return Ok(());
        }
        let _keeper = self.keeper()?;
        for entry in fs::read_dir(&dir)? {
            let file = entry?.path();
            let text = fs::read(&file)?;
            let mut lines = text.split(|b| *b == b'\n').filter(|l| !l.is_empty());
            let Some(head) = lines.next() else { continue };
            let _leave = self.writing()?;
            let place = |n: usize| Path::new(OsStr::from_bytes(&head[n..]));
            if head.starts_with(b"line\t") {
                let all: Vec<_> = lines.map(String::from_utf8_lossy).collect();
                // The account may have been removed meanwhile, and its folder with it.
                if place(5).parent().is_some_and(Path::is_dir) && !all.is_empty() {
                    add(place(5), &all.join("\n"))?;
                }
            } else if head.starts_with(b"missed\t") && place(7).parent().is_some_and(Path::is_dir) {
                lines.try_for_each(|l| missed(place(7), &String::from_utf8_lossy(l)))?;
            }
            fs::remove_file(file)?;
        }
        Ok(())
    }
}
