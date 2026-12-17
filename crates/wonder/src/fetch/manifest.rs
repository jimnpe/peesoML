//! Append-only, crash-safe manifest of every book the fetcher has handled.
//!
//! One tab-separated record per line; the last record for an id wins. Each append is
//! flushed and `fsync`ed, and a torn final line (power loss mid-write) is ignored on load,
//! so a resumed run never loses more than the book it was working on.
//! Records hold catalog metadata only (id, title, author, dates, rights), never book text.

use std::collections::HashMap;
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufRead, BufReader, Write};
use std::os::unix::fs::FileExt;
use std::path::{Path, PathBuf};

const HEADER: &str = "# wonder manifest v1: id\tstatus\tparagraphs\tchapters\tbytes\tunix_time\ttitle\tauthors\tissued\trights";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BookStatus {
    /// Downloaded, stripped and spooled as paragraphs, waiting to be encoded.
    Fetched,
    /// Encoded into concept vectors; the spooled text has been deleted.
    Encoded,
    /// No text file on the mirror. Not retried.
    Missing,
    /// No Gutenberg start marker or no usable paragraphs. Not retried.
    Rejected,
    /// Network or I/O error. Retried on the next run.
    Failed,
}

impl BookStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Fetched => "fetched",
            Self::Encoded => "encoded",
            Self::Missing => "missing",
            Self::Rejected => "rejected",
            Self::Failed => "failed",
        }
    }

    fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "fetched" => Self::Fetched,
            "encoded" => Self::Encoded,
            "missing" => Self::Missing,
            "rejected" => Self::Rejected,
            "failed" => Self::Failed,
            _ => return None,
        })
    }

    /// Whether a later run should skip this book.
    pub fn is_final(self) -> bool {
        !matches!(self, Self::Failed)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ManifestRecord {
    pub id: u32,
    pub status: BookStatus,
    pub paragraphs: u32,
    pub chapters: u32,
    pub bytes: u64,
    pub unix_time: u64,
    pub title: String,
    pub authors: String,
    pub issued: String,
    pub rights: String,
}

fn clean(field: &str) -> String {
    field.replace(['\t', '\n', '\r'], " ")
}

impl ManifestRecord {
    fn to_line(&self) -> String {
        format!(
            "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
            self.id,
            self.status.as_str(),
            self.paragraphs,
            self.chapters,
            self.bytes,
            self.unix_time,
            clean(&self.title),
            clean(&self.authors),
            clean(&self.issued),
            clean(&self.rights)
        )
    }

    fn from_line(line: &str) -> Option<Self> {
        let f: Vec<&str> = line.split('\t').collect();
        if f.len() != 10 {
            return None;
        }
        Some(Self {
            id: f[0].parse().ok()?,
            status: BookStatus::parse(f[1])?,
            paragraphs: f[2].parse().ok()?,
            chapters: f[3].parse().ok()?,
            bytes: f[4].parse().ok()?,
            unix_time: f[5].parse().ok()?,
            title: f[6].to_string(),
            authors: f[7].to_string(),
            issued: f[8].to_string(),
            rights: f[9].to_string(),
        })
    }
}

/// In-memory view of the manifest (latest record per id) plus an append handle.
pub struct Manifest {
    path: PathBuf,
    records: HashMap<u32, ManifestRecord>,
}

impl Manifest {
    /// Opens (or creates) the manifest at `path`, replaying every complete record.
    pub fn open(path: &Path) -> io::Result<Self> {
        let mut records = HashMap::new();
        if path.exists() {
            for line in BufReader::new(File::open(path)?).lines() {
                let line = line?;
                if let Some(rec) = ManifestRecord::from_line(&line) {
                    records.insert(rec.id, rec);
                }
            }
        } else {
            if let Some(dir) = path.parent() {
                fs::create_dir_all(dir)?;
            }
            fs::write(path, format!("{HEADER}\n"))?;
        }
        Ok(Self { path: path.to_path_buf(), records })
    }

    pub fn get(&self, id: u32) -> Option<&ManifestRecord> {
        self.records.get(&id)
    }

    /// True if a previous run finished with this book (any status except `failed`).
    pub fn is_done(&self, id: u32) -> bool {
        self.get(id).is_some_and(|r| r.status.is_final())
    }

    pub fn records(&self) -> impl Iterator<Item = &ManifestRecord> {
        self.records.values()
    }

    pub fn count(&self, status: BookStatus) -> usize {
        self.records.values().filter(|r| r.status == status).count()
    }

    /// Appends `record` durably, then updates the in-memory view.
    pub fn append(&mut self, record: ManifestRecord) -> io::Result<()> {
        let mut file = OpenOptions::new().read(true).append(true).open(&self.path)?;
        // Start on a fresh line in case a previous run died mid-write.
        let len = file.metadata()?.len();
        let mut last = *b"\n";
        if len > 0 {
            file.read_exact_at(&mut last, len - 1)?;
        }
        if last[0] != b'\n' {
            file.write_all(b"\n")?;
        }
        file.write_all(record.to_line().as_bytes())?;
        file.write_all(b"\n")?;
        file.sync_data()?;
        self.records.insert(record.id, record);
        Ok(())
    }
}
