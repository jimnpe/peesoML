//! A text file whose lines are sorted by a key, mapped and searched in place: comment lines
//! starting with `#` first, then one record per line. Nothing is loaded.

use std::io;
use std::path::Path;

use crate::MappedBytes;

pub struct SortedLines {
    file: MappedBytes,
    /// Where the records start.
    start: usize,
    /// Rest of the `#credit<TAB>…` line, which every such file must have.
    pub credit: String,
}

impl SortedLines {
    pub fn open(path: &Path) -> io::Result<Self> {
        let named = |e: io::Error| io::Error::new(e.kind(), format!("{}: {e}", path.display()));
        let file = MappedBytes::open(path).map_err(named)?;
        let (mut start, mut credit) = (0, None);
        while file.get(start) == Some(&b'#') {
            let end = file[start..].iter().position(|&b| b == b'\n').map_or(file.len(), |n| start + n + 1);
            let line = String::from_utf8_lossy(&file[start..end]);
            credit = credit.or_else(|| line.strip_prefix("#credit\t").map(|c| c.trim().to_string()));
            start = end;
        }
        let credit = credit.ok_or_else(|| named(io::Error::new(io::ErrorKind::InvalidData, "no #credit line at its start")))?;
        Ok(Self { file, start, credit })
    }

    /// The line at `at` (the start of a line), without its end.
    fn line(&self, at: usize) -> &[u8] {
        let rest = &self.file[at..];
        &rest[..rest.iter().position(|&b| b == b'\n').unwrap_or(rest.len())]
    }

    /// The records whose key is `key`, in the file's order. `key_of` makes a record's key from
    /// its first field; the file must be sorted by it.
    pub fn equal(&self, key: &str, key_of: impl Fn(&str) -> String) -> Vec<&str> {
        let key_at = |at: usize| key_of(&String::from_utf8_lossy(self.line(at).split(|&b| b == b'\t').next().unwrap_or_default()));
        let (mut lo, mut hi) = (self.start, self.file.len());
        // The first line whose key is not smaller; `lo` and `hi` are always starts of lines.
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            let at = self.file[lo..mid].iter().rposition(|&b| b == b'\n').map_or(lo, |n| lo + n + 1);
            if key_at(at).as_str() < key { lo = at + self.line(at).len() + 1 } else { hi = at }
        }
        let mut out = Vec::new();
        while lo < self.file.len() && key_at(lo) == key {
            out.extend(std::str::from_utf8(self.line(lo)).ok());
            lo += self.line(lo).len() + 1;
        }
        out
    }
}
