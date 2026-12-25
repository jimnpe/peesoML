//! Brings files to disk.

use std::fs::{self, File};
use std::io;
use std::path::Path;

/// A file that is gone was deleted before the pause began.
fn unless_gone<T>(r: io::Result<T>, path: &Path) -> io::Result<Option<T>> {
    match r {
        Ok(t) => Ok(Some(t)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(io::Error::new(e.kind(), format!("{}: {e}", path.display()))),
    }
}

/// Syncs a file, or a folder with all that is in it. Links inside a folder are not followed.
pub fn tree(path: &Path) -> io::Result<()> {
    let Some(kind) = unless_gone(fs::metadata(path), path)? else { return Ok(()) };
    if kind.is_dir() {
        for entry in unless_gone(fs::read_dir(path), path)?.into_iter().flatten() {
            let entry = entry?;
            if entry.file_type()?.is_symlink() {
                continue;
            }
            tree(&entry.path())?;
        }
    } else if !kind.is_file() {
        return Ok(());
    }
    // The folder last: its list of names is what makes a rename last.
    unless_gone(File::open(path).and_then(|f| f.sync_all()), path).map(|_| ())
}
