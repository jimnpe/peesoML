//! Append-only text journal (`memories.jsonl`). The `.hdc` images hold vectors only; the
//! words of each memory live here, one JSON object per line:
//! `{"op":"add","id":7,"ts":1734531000,"text":"..."}` or `{"op":"forget","id":7}`.

use std::collections::BTreeMap;
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufRead, BufReader, Write};
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MemoryText {
    pub id: u64,
    pub created_unix: u64,
    pub text: String,
}

pub struct Journal {
    path: PathBuf,
}

impl Journal {
    pub fn new(path: PathBuf) -> Self {
        Self { path }
    }

    /// Replays the journal into the live set of memories (forgotten ones removed).
    pub fn load(&self) -> io::Result<BTreeMap<u64, MemoryText>> {
        let mut live = BTreeMap::new();
        let file = match File::open(&self.path) {
            Ok(f) => f,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(live),
            Err(e) => return Err(e),
        };
        for line in BufReader::new(file).lines() {
            let line = line?;
            let Ok(v) = serde_json::from_str::<Value>(&line) else {
                continue; // a torn last line after a crash is skipped, not fatal
            };
            let Some(id) = v["id"].as_u64() else { continue };
            match v["op"].as_str() {
                Some("add") => {
                    let text = v["text"].as_str().unwrap_or_default().to_string();
                    let created_unix = v["ts"].as_u64().unwrap_or(0);
                    live.insert(id, MemoryText { id, created_unix, text });
                }
                Some("forget") => {
                    live.remove(&id);
                }
                _ => {}
            }
        }
        Ok(live)
    }

    pub fn append_add(&self, m: &MemoryText) -> io::Result<()> {
        self.append(&json!({"op": "add", "id": m.id, "ts": m.created_unix, "text": m.text}))
    }

    /// Appends many memories with one sync at the end (bulk import).
    pub fn append_adds(&self, ms: &[MemoryText]) -> io::Result<()> {
        let mut f = io::BufWriter::new(OpenOptions::new().create(true).append(true).open(&self.path)?);
        for m in ms {
            writeln!(f, "{}", json!({"op": "add", "id": m.id, "ts": m.created_unix, "text": m.text}))?;
        }
        f.into_inner().map_err(|e| e.into_error())?.sync_data()
    }

    pub fn append_forget(&self, id: u64) -> io::Result<()> {
        self.append(&json!({"op": "forget", "id": id}))
    }

    fn append(&self, v: &Value) -> io::Result<()> {
        let mut f = OpenOptions::new().create(true).append(true).open(&self.path)?;
        writeln!(f, "{v}")?;
        f.sync_data()
    }

    /// Rewrites the journal so it holds only live memories (drops forgotten text for good).
    pub fn compact(&self, live: &BTreeMap<u64, MemoryText>) -> io::Result<()> {
        let tmp = tmp_path(&self.path);
        {
            let mut f = File::create(&tmp)?;
            for m in live.values() {
                let v = json!({"op": "add", "id": m.id, "ts": m.created_unix, "text": m.text});
                writeln!(f, "{v}")?;
            }
            f.sync_all()?;
        }
        fs::rename(tmp, &self.path)
    }
}

pub(crate) fn tmp_path(path: &Path) -> PathBuf {
    let mut s = path.as_os_str().to_owned();
    s.push(".tmp");
    PathBuf::from(s)
}
