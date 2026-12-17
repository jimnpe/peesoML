//! Bounded replay reservoir for later "dreaming": a uniform random sample (reservoir
//! sampling, Algorithm R) of the context → next pairs read so far. Each entry keeps only
//! concept bags and its source (book id and paragraph index), never text. Memory is fixed by
//! `capacity`, however much is read.

use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use crate::eval::splitmix;

const MAGIC: &[u8; 8] = b"WONDRPL1";

pub type Bag = Vec<(u64, u16)>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReplayEntry {
    pub book: u32,
    /// Paragraph index of `next` within its book.
    pub next_index: u32,
    /// Context bags, oldest first.
    pub context: Vec<Bag>,
    pub next: Bag,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reservoir {
    pub capacity: usize,
    pub seed: u64,
    /// Pairs offered so far.
    pub seen: u64,
    pub entries: Vec<ReplayEntry>,
}

impl Reservoir {
    pub fn new(capacity: usize, seed: u64) -> Self {
        Self { capacity, seed, seen: 0, entries: Vec::new() }
    }

    /// Offers one pair; `make` is called only if the pair is kept.
    pub fn offer(&mut self, make: impl FnOnce() -> ReplayEntry) {
        self.seen += 1;
        if self.entries.len() < self.capacity {
            self.entries.push(make());
            return;
        }
        let j = (splitmix(self.seed ^ self.seen) % self.seen) as usize;
        if j < self.capacity {
            self.entries[j] = make();
        }
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        let mut out = Vec::new();
        out.extend_from_slice(MAGIC);
        out.extend_from_slice(&(self.capacity as u32).to_le_bytes());
        out.extend_from_slice(&self.seed.to_le_bytes());
        out.extend_from_slice(&self.seen.to_le_bytes());
        out.extend_from_slice(&(self.entries.len() as u32).to_le_bytes());
        let put_bag = |out: &mut Vec<u8>, bag: &Bag| {
            out.extend_from_slice(&(bag.len() as u16).to_le_bytes());
            for (id, n) in bag {
                out.extend_from_slice(&id.to_le_bytes());
                out.extend_from_slice(&n.to_le_bytes());
            }
        };
        for e in &self.entries {
            out.extend_from_slice(&e.book.to_le_bytes());
            out.extend_from_slice(&e.next_index.to_le_bytes());
            out.push(e.context.len() as u8);
            for bag in &e.context {
                put_bag(&mut out, bag);
            }
            put_bag(&mut out, &e.next);
        }
        let tmp = PathBuf::from(format!("{}.tmp", path.display()));
        let mut f = fs::File::create(&tmp)?;
        f.write_all(&out)?;
        f.sync_all()?;
        fs::rename(tmp, path)
    }

    pub fn load(path: &Path) -> io::Result<Self> {
        let mut bytes = Vec::new();
        fs::File::open(path)?.read_to_end(&mut bytes)?;
        let mut at = 0usize;
        let bad = || io::Error::new(io::ErrorKind::InvalidData, "not a wonder replay file");
        let mut take = |n: usize| -> io::Result<&[u8]> {
            let s = bytes.get(at..at + n).ok_or_else(bad)?;
            at += n;
            Ok(s)
        };
        if take(8)? != MAGIC {
            return Err(bad());
        }
        let u32_le = |b: &[u8]| u32::from_le_bytes(b.try_into().expect("4 bytes"));
        let u64_le = |b: &[u8]| u64::from_le_bytes(b.try_into().expect("8 bytes"));
        let capacity = u32_le(take(4)?) as usize;
        let seed = u64_le(take(8)?);
        let seen = u64_le(take(8)?);
        let count = u32_le(take(4)?) as usize;
        let mut entries = Vec::with_capacity(count.min(capacity));
        for _ in 0..count {
            let book = u32_le(take(4)?);
            let next_index = u32_le(take(4)?);
            let n_ctx = take(1)?[0] as usize;
            let mut bags = Vec::with_capacity(n_ctx + 1);
            for _ in 0..=n_ctx {
                let len = u16::from_le_bytes(take(2)?.try_into().expect("2 bytes")) as usize;
                let mut bag = Vec::with_capacity(len);
                for _ in 0..len {
                    let id = u64_le(take(8)?);
                    let n = u16::from_le_bytes(take(2)?.try_into().expect("2 bytes"));
                    bag.push((id, n));
                }
                bags.push(bag);
            }
            let next = bags.pop().expect("n_ctx + 1 bags");
            entries.push(ReplayEntry { book, next_index, context: bags, next });
        }
        Ok(Self { capacity, seed, seen, entries })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(i: u32) -> ReplayEntry {
        ReplayEntry { book: i / 100, next_index: i % 100, context: vec![vec![(u64::from(i), 1)]], next: vec![(7, 2)] }
    }

    #[test]
    fn stays_bounded_and_samples_the_whole_stream() {
        let mut r = Reservoir::new(100, 9);
        for i in 0..10_000 {
            r.offer(|| entry(i));
        }
        assert_eq!((r.entries.len(), r.seen), (100, 10_000));
        let late = r.entries.iter().filter(|e| e.book >= 50).count();
        assert!((30..70).contains(&late), "{late} of 100 from the second half");
    }

    #[test]
    fn round_trips_through_a_file() {
        let path = std::env::temp_dir().join(format!("wonder_replay_{}", std::process::id()));
        let mut r = Reservoir::new(4, 1);
        for i in 0..10 {
            r.offer(|| entry(i));
        }
        r.save(&path).unwrap();
        assert_eq!(Reservoir::load(&path).unwrap(), r);
        std::fs::remove_file(path).unwrap();
    }
}
