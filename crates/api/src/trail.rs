//! The audit trail of requests: `time<TAB>account<TAB>key id<TAB>route<TAB>status<TAB>ms`.
//! Never a word of a message, an answer, a key or an unknown path. While a backup is made the lines are
//! held, and added after it (crate `maintenance`).

use std::fs::OpenOptions;
use std::io;
use std::path::{Path, PathBuf};

pub struct Trail {
    path: PathBuf,
    now: fn() -> String,
}

pub struct Entry<'a> {
    pub account: &'a str,
    pub key: &'a str,
    pub route: &'a str,
    pub status: u16,
    pub ms: u128,
}

impl Trail {
    /// Appends to the file at `path`; `now` gives the time (UTC).
    pub fn open(path: &Path, now: fn() -> String) -> io::Result<Self> {
        // A trail that can't be written is found out now, not at the first request.
        OpenOptions::new().create(true).append(true).open(path)?;
        Ok(Self { path: path.to_path_buf(), now })
    }

    pub fn note(&self, e: &Entry) -> io::Result<()> {
        let line = format!("{}\t{}\t{}\t{}\t{}\t{} ms", (self.now)(), e.account, e.key, e.route, e.status, e.ms);
        maintenance::append(&self.path, &line)
    }
}
