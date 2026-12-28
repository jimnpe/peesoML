//! A graph image's name table, searched in place. `<image>.names` (`id\tname[\tlabel]` per
//! line) is memory-mapped, and so is its sorted index `<image>.names.idx`, built once from it
//! (and rebuilt when the names file or the image changes). Lookups are binary searches, so
//! opening a large image costs no heap for its names.
//!
//! Index layout (little-endian): magic, `.names` length, `.names` mtime (ns), line count `n`,
//! node count `m`; then `n` u32 line offsets sorted by (name, offset), `n` sorted by
//! (id, offset), and `m` (u64 concept id, u32 node, u32 0) records sorted by id.

use fs_err as fs;
use std::io::{self, Write};
use std::ops::Deref;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use storage_mmap::{HdcMmap, MappedBytes};

const MAGIC: &[u8; 8] = b"PNAMEIX1";
const HEAD: usize = 40;

enum Bytes {
    Mapped(MappedBytes),
    /// The index kept in memory when it can't be written next to the image.
    Owned(Vec<u8>),
}

impl Deref for Bytes {
    type Target = [u8];
    fn deref(&self) -> &[u8] {
        match self {
            Bytes::Mapped(m) => m,
            Bytes::Owned(v) => v,
        }
    }
}

pub struct NameTable {
    text: MappedBytes,
    idx: Bytes,
    n: usize,
    m: usize,
}

fn u64_at(b: &[u8], at: usize) -> u64 {
    u64::from_le_bytes(b[at..at + 8].try_into().expect("8 bytes"))
}

fn u32_at(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(b[at..at + 4].try_into().expect("4 bytes"))
}

/// The line at `off`: (id, name, label).
fn line_at(text: &[u8], off: usize) -> (Option<u64>, &[u8], Option<&[u8]>) {
    let end = text[off..].iter().position(|&c| c == b'\n').map_or(text.len(), |p| off + p);
    let mut cols = text[off..end].split(|&c| c == b'\t');
    let id = cols.next().and_then(|c| std::str::from_utf8(c).ok()?.trim_end_matches('\r').parse().ok());
    let name = cols.next().unwrap_or(b"");
    (id, name.strip_suffix(b"\r").unwrap_or(name), cols.next())
}

fn stamp(names: &Path) -> io::Result<(u64, u64)> {
    let meta = fs::metadata(names)?;
    let mtime = meta.modified()?.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_nanos() as u64);
    Ok((meta.len(), mtime))
}

/// Builds the index bytes for `text` (lines with an id and a name only).
fn build(text: &[u8], (len, mtime): (u64, u64), mmap: &HdcMmap) -> Vec<u8> {
    let mut lines: Vec<(u64, u32)> = Vec::new();
    let mut off = 0;
    while off < text.len() {
        if let (Some(id), name, _) = line_at(text, off)
            && !name.is_empty()
        {
            lines.push((id, off as u32));
        }
        off = text[off..].iter().position(|&c| c == b'\n').map_or(text.len(), |p| off + p + 1);
    }
    let mut by_name: Vec<u32> = lines.iter().map(|l| l.1).collect();
    by_name.sort_by(|&a, &b| line_at(text, a as usize).1.cmp(line_at(text, b as usize).1).then(a.cmp(&b)));
    lines.sort_unstable();
    let mut nodes: Vec<(u64, u32)> = mmap.metas().iter().enumerate().map(|(i, m)| (m.concept_id, i as u32)).collect();
    nodes.sort_unstable();
    let mut out = Vec::with_capacity(HEAD + 8 * lines.len() + 16 * nodes.len());
    out.extend_from_slice(MAGIC);
    for v in [len, mtime, lines.len() as u64, nodes.len() as u64] {
        out.extend_from_slice(&v.to_le_bytes());
    }
    by_name.iter().for_each(|o| out.extend_from_slice(&o.to_le_bytes()));
    lines.iter().for_each(|l| out.extend_from_slice(&l.1.to_le_bytes()));
    for (id, node) in nodes {
        out.extend_from_slice(&id.to_le_bytes());
        out.extend_from_slice(&node.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
    }
    out
}

fn fresh(idx: &[u8], (len, mtime): (u64, u64), nodes: usize) -> bool {
    idx.len() >= HEAD && &idx[..8] == MAGIC && u64_at(idx, 8) == len && u64_at(idx, 16) == mtime && u64_at(idx, 32) == nodes as u64 && {
        let (n, m) = (u64_at(idx, 24) as usize, nodes);
        idx.len() == HEAD + 8 * n + 16 * m
    }
}

impl NameTable {
    /// Maps `names` and its index, building the index (next to it, or in memory when that
    /// directory can't be written) when it is missing or stale.
    pub fn open(names: &Path, mmap: &HdcMmap) -> io::Result<Self> {
        let text = MappedBytes::open(names)?;
        let st = stamp(names)?;
        let nodes = mmap.metas().len();
        let path = PathBuf::from(format!("{}.idx", names.display()));
        let mapped = MappedBytes::open(&path).ok().filter(|b| fresh(b, st, nodes));
        let idx = match mapped {
            Some(b) => Bytes::Mapped(b),
            None => {
                let bytes = build(&text, st, mmap);
                let tmp = PathBuf::from(format!("{}.tmp", path.display()));
                // The index of what was read online lies with someone's memory, so it can be paused too.
                let leave = maintenance::writing();
                let written = leave.and_then(|_leave| fs::File::create(&tmp).and_then(|mut f| f.write_all(&bytes)).and_then(|_| fs::rename(&tmp, &path)));
                match written.and_then(|_| MappedBytes::open(&path)) {
                    Ok(b) if fresh(&b, st, nodes) => Bytes::Mapped(b),
                    _ => Bytes::Owned(bytes),
                }
            }
        };
        let n = u64_at(&idx, 24) as usize;
        Ok(Self { text, idx, n, m: nodes })
    }

    fn by_name(&self, i: usize) -> usize {
        u32_at(&self.idx, HEAD + 4 * i) as usize
    }

    fn by_id(&self, i: usize) -> usize {
        u32_at(&self.idx, HEAD + 4 * (self.n + i)) as usize
    }

    /// First position in `0..len` where `ge(i)` holds (it must be monotone).
    fn lower(len: usize, ge: impl Fn(usize) -> bool) -> usize {
        let (mut lo, mut hi) = (0, len);
        while lo < hi {
            let mid = (lo + hi) / 2;
            if ge(mid) { hi = mid } else { lo = mid + 1 }
        }
        lo
    }

    /// Ids named exactly `name`, in file order (duplicates of the first left out).
    pub fn ids(&self, name: &str) -> Vec<u64> {
        let key = name.as_bytes();
        let start = Self::lower(self.n, |i| line_at(&self.text, self.by_name(i)).1 >= key);
        let mut ids: Vec<u64> = Vec::new();
        for i in start..self.n {
            let (id, n, _) = line_at(&self.text, self.by_name(i));
            if n != key {
                break;
            }
            if let Some(id) = id
                && ids.first() != Some(&id)
            {
                ids.push(id);
            }
        }
        ids
    }

    /// The first concept named exactly `name`.
    pub fn first(&self, name: &str) -> Option<u64> {
        self.ids(name).first().copied()
    }

    /// Lines of `id`, in file order: (name, label).
    fn lines_of(&self, id: u64) -> impl Iterator<Item = (&[u8], Option<&[u8]>)> {
        let start = Self::lower(self.n, |i| line_at(&self.text, self.by_id(i)).0.unwrap_or(0) >= id);
        (start..self.n).map(move |i| line_at(&self.text, self.by_id(i))).take_while(move |l| l.0 == Some(id)).map(|l| (l.1, l.2))
    }

    /// The name of `id` (its first line).
    pub fn name(&self, id: u64) -> Option<String> {
        self.lines_of(id).next().map(|l| String::from_utf8_lossy(l.0).into_owned())
    }

    /// The original-case label of `id` (third column; the last line that has one).
    pub fn label(&self, id: u64) -> Option<&str> {
        self.lines_of(id).filter_map(|l| l.1).last().and_then(|b| std::str::from_utf8(b).ok())
    }

    /// The image's node index of concept `id`.
    pub fn node(&self, id: u64) -> Option<usize> {
        let at = |i: usize| HEAD + 8 * self.n + 16 * i;
        let i = Self::lower(self.m, |i| u64_at(&self.idx, at(i)) >= id);
        (i < self.m && u64_at(&self.idx, at(i)) == id).then(|| u32_at(&self.idx, at(i) + 8) as usize)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use storage_mmap::{HyperVector10k, NodeMeta, RESTING_SALIENCE_Q16, write_hdc_file};

    #[test]
    fn lookups_match_the_names_file_and_index_is_rebuilt_when_stale() {
        let dir = std::env::temp_dir().join("peesoml_names_table");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let image = dir.join("g.hdc");
        let meta = |id| NodeMeta { concept_id: id, edge_start: 0, edge_len: 0, flags: 0, base_potential: 0.0, base_salience_q16: RESTING_SALIENCE_Q16, plasticity_flags: 0, tag: 0, last_spike_tick: 0 };
        write_hdc_file(&image, &[HyperVector10k::from_label("a"), HyperVector10k::from_label("b")], &[meta(30), meta(7)], &[]).unwrap();
        let names = dir.join("g.hdc.names");
        fs::write(&names, "30\tcat\tCAT\n7\tcat\n9\tdog\n30\tfeline\n").unwrap();
        let t = NameTable::open(&names, &HdcMmap::open(&image).unwrap()).unwrap();
        assert_eq!(t.ids("cat"), vec![30, 7]);
        assert_eq!(t.first("dog"), Some(9));
        assert_eq!(t.first("ca"), None);
        assert_eq!(t.name(30).as_deref(), Some("cat"));
        assert_eq!(t.label(30), Some("CAT"));
        assert_eq!((t.node(30), t.node(7), t.node(9)), (Some(0), Some(1), None));
        assert!(dir.join("g.hdc.names.idx").exists());
        drop(t);
        fs::write(&names, "5\tbird\n").unwrap();
        let t = NameTable::open(&names, &HdcMmap::open(&image).unwrap()).unwrap();
        assert_eq!((t.first("bird"), t.first("cat")), (Some(5), None));
        let _ = fs::remove_dir_all(&dir);
    }
}
