//! The audit trail of requests: `time<TAB>account<TAB>key id<TAB>route<TAB>status<TAB>ms`.
//! Never a word of a message, an answer, a key or an unknown path.

use std::fs::{File, OpenOptions};
use std::io::{self, Write};
use std::path::Path;
use std::sync::Mutex;

pub struct Trail {
    file: Mutex<File>,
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
        Ok(Self { file: Mutex::new(OpenOptions::new().create(true).append(true).open(path)?), now })
    }

    pub fn note(&self, e: &Entry) -> io::Result<()> {
        let line = format!("{}\t{}\t{}\t{}\t{}\t{} ms\n", (self.now)(), e.account, e.key, e.route, e.status, e.ms);
        self.file.lock().unwrap_or_else(|p| p.into_inner()).write_all(line.as_bytes())
    }
}
