//! Small tab-separated files next to the personal store: one line per item, written whole
//! through a temporary file, so a crash never leaves half a list.

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

/// `personal.hdc` + ".missed" → `personal.hdc.missed`.
pub fn beside(personal: &Path, suffix: &str) -> PathBuf {
    let mut p = personal.as_os_str().to_owned();
    p.push(suffix);
    PathBuf::from(p)
}

/// A field without tabs or line breaks.
pub fn clean(s: &str) -> String {
    s.replace(['\t', '\n', '\r'], " ")
}

/// The fields of every line, comments left out. No file is an empty list.
pub fn read(path: &Path) -> io::Result<Vec<Vec<String>>> {
    let text = match fs::read_to_string(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => String::new(),
        other => other?,
    };
    Ok(text.lines().filter(|l| !l.is_empty() && !l.starts_with('#')).map(|l| l.split('\t').map(str::to_string).collect()).collect())
}

/// Writes the list; an empty one removes the file. Refused while a backup is made.
pub fn write(path: &Path, header: &str, rows: impl Iterator<Item = Vec<String>>) -> io::Result<()> {
    let _leave = maintenance::writing()?;
    let lines: Vec<String> = rows.map(|r| r.iter().map(|f| clean(f)).collect::<Vec<_>>().join("\t")).collect();
    if lines.is_empty() {
        return match fs::remove_file(path) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        };
    }
    let tmp = beside(path, ".tmp");
    let mut f = fs::File::create(&tmp)?;
    writeln!(f, "# {header}\n{}", lines.join("\n"))?;
    f.sync_all()?;
    fs::rename(&tmp, path)
}
