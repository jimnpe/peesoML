//! Inverted index from active unit to items, built in two streaming passes (count, fill) so
//! only the postings themselves are ever in memory.

use std::fs;
use std::io::{self, Read, Write};
use std::path::Path;

const MAGIC: &[u8; 8] = b"FLYIDX01";

#[derive(Debug, Default, PartialEq)]
pub struct FlyIndex {
    /// CSR offsets, one per unit plus one.
    start: Vec<u32>,
    items: Vec<u32>,
    n_items: usize,
}

impl FlyIndex {
    /// Builds the index of `n_items` items over `units` units; `code(i)` gives item `i`'s
    /// active units and is called twice per item.
    pub fn build(units: usize, n_items: usize, mut code: impl FnMut(usize) -> Vec<u32>) -> Self {
        let mut start = vec![0u32; units + 1];
        for i in 0..n_items {
            for u in code(i) {
                start[u as usize + 1] += 1;
            }
        }
        for u in 0..units {
            start[u + 1] += start[u];
        }
        let mut fill = start.clone();
        let mut items = vec![0u32; start[units] as usize];
        for i in 0..n_items {
            for u in code(i) {
                items[fill[u as usize] as usize] = i as u32;
                fill[u as usize] += 1;
            }
        }
        Self { start, items, n_items }
    }

    pub fn postings(&self) -> usize {
        self.items.len()
    }

    /// Bytes held in memory (and on disk, plus a small header).
    pub fn bytes(&self) -> usize {
        4 * (self.start.len() + self.items.len())
    }

    /// Up to `limit` items sharing the most active units with `code` (ties: lower item
    /// first), with their shared-unit counts.
    pub fn candidates(&self, code: &[u32], limit: usize) -> Vec<(u32, u32)> {
        let mut count = vec![0u32; self.n_items];
        let mut touched: Vec<u32> = Vec::new();
        for &u in code {
            let (a, b) = (self.start[u as usize] as usize, self.start[u as usize + 1] as usize);
            for &i in &self.items[a..b] {
                if count[i as usize] == 0 {
                    touched.push(i);
                }
                count[i as usize] += 1;
            }
        }
        let mut out: Vec<(u32, u32)> = touched.into_iter().map(|i| (i, count[i as usize])).collect();
        let key = |&(i, n): &(u32, u32)| (std::cmp::Reverse(n), i);
        if limit < out.len() {
            out.select_nth_unstable_by_key(limit, key);
            out.truncate(limit);
        }
        out.sort_unstable_by_key(key);
        out
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        let mut f = io::BufWriter::new(fs::File::create(path)?);
        f.write_all(MAGIC)?;
        for x in [self.start.len() as u64, self.items.len() as u64, self.n_items as u64] {
            f.write_all(&x.to_le_bytes())?;
        }
        for x in self.start.iter().chain(&self.items) {
            f.write_all(&x.to_le_bytes())?;
        }
        f.flush()
    }

    /// Reads the index in chunks, so loading never holds the file twice.
    pub fn load(path: &Path) -> io::Result<Self> {
        let mut f = io::BufReader::new(fs::File::open(path)?);
        let bad = || io::Error::new(io::ErrorKind::InvalidData, format!("{}: not a FlyHash index", path.display()));
        let mut head = [0u8; 32];
        f.read_exact(&mut head).map_err(|_| bad())?;
        if &head[..8] != MAGIC {
            return Err(bad());
        }
        let word = |i: usize| u64::from_le_bytes(head[8 + 8 * i..16 + 8 * i].try_into().unwrap()) as usize;
        let (n_start, n_postings, n_items) = (word(0), word(1), word(2));
        let expected = 32 + 4 * (n_start as u64 + n_postings as u64);
        if fs::metadata(path)?.len() != expected {
            return Err(bad());
        }
        let mut read = |n: usize| -> io::Result<Vec<u32>> {
            let mut out = Vec::with_capacity(n);
            let mut buf = vec![0u8; 1 << 20];
            while out.len() < n {
                let take = ((n - out.len()) * 4).min(buf.len());
                f.read_exact(&mut buf[..take])?;
                out.extend(buf[..take].chunks_exact(4).map(|c| u32::from_le_bytes(c.try_into().unwrap())));
            }
            Ok(out)
        };
        let start = read(n_start)?;
        let items = read(n_postings)?;
        Ok(Self { start, items, n_items })
    }
}
