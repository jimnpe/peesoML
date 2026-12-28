//! Words close in meaning (`<image>.near`), for asking "Did you mean …?" about a word peesoML
//! has no facts for. Built once by `peeso-cli compile-near` from ConceptNet Numberbatch
//! (CC BY-SA 4.0): for every word its nearest concepts, already worked out, so a lookup is a
//! binary search in a memory-mapped file and no vectors are loaded or scanned.
//!
//! Layout (little-endian): magic, word count `n`, neighbours per word `k`; `n + 1` u32 text
//! offsets; `n * k` u32 word numbers, nearest first (`u32::MAX`: none); `n * k` u8 closeness
//! (0 to 255 for a cosine of 0 to 1); the words, sorted.

mod build;

use std::cell::OnceCell;
use std::io;
use std::path::{Path, PathBuf};

use storage_mmap::MappedBytes;

pub use build::{Built, build};

const MAGIC: &[u8; 8] = b"PNEAR001";
const HEAD: usize = 16;

/// Opened on the first word it is asked about.
pub struct Near {
    path: PathBuf,
    file: OnceCell<Option<MappedBytes>>,
}

fn u32_at(b: &[u8], at: usize) -> usize {
    u32::from_le_bytes(b[at..at + 4].try_into().expect("4 bytes")) as usize
}

fn valid(b: &[u8]) -> bool {
    b.len() >= HEAD && &b[..8] == MAGIC && {
        let (n, k) = (u32_at(b, 8), u32_at(b, 12));
        let text = HEAD + 4 * (n + 1) + 5 * n * k;
        b.len() >= text && b.len() == text + u32_at(b, HEAD + 4 * n)
    }
}

/// `conceptnet.hdc` → `conceptnet.hdc.near`.
pub fn path_of(image: &Path) -> PathBuf {
    PathBuf::from(format!("{}.near", image.display()))
}

impl Near {
    pub fn beside(image: &Path) -> Self {
        Self { path: path_of(image), file: OnceCell::new() }
    }

    fn bytes(&self) -> Option<&[u8]> {
        self.file.get_or_init(|| MappedBytes::open(&self.path).ok().filter(|b| valid(b))).as_deref()
    }

    /// Whether there is no such file, or not a usable one.
    pub fn is_empty(&self) -> bool {
        self.bytes().is_none()
    }

    /// The concepts nearest to `word` and how close they are (0 to 1), nearest first.
    pub fn of(&self, word: &str) -> Vec<(String, f32)> {
        let Some(b) = self.bytes() else { return Vec::new() };
        let (n, k) = (u32_at(b, 8), u32_at(b, 12));
        let near = HEAD + 4 * (n + 1);
        let text = near + 5 * n * k;
        let name = |i: usize| &b[text + u32_at(b, HEAD + 4 * i)..text + u32_at(b, HEAD + 4 * i + 4)];
        let (mut lo, mut hi) = (0, n);
        while lo < hi {
            let mid = (lo + hi) / 2;
            if name(mid) < word.as_bytes() { lo = mid + 1 } else { hi = mid }
        }
        if lo == n || name(lo) != word.as_bytes() {
            return Vec::new();
        }
        (lo * k..(lo + 1) * k)
            .map(|j| (u32_at(b, near + 4 * j), b[near + 4 * n * k + j]))
            .take_while(|(i, _)| *i < n)
            .map(|(i, c)| (String::from_utf8_lossy(name(i)).into_owned(), f32::from(c) / 255.0))
            .collect()
    }
}

/// Writes the file. `words` are sorted; `near` holds up to `k` (word number, closeness) each.
fn write(path: &Path, words: &[&str], near: &[Vec<(u32, f32)>], k: usize) -> io::Result<()> {
    let mut out = MAGIC.to_vec();
    out.extend((words.len() as u32).to_le_bytes());
    out.extend((k as u32).to_le_bytes());
    let mut at = 0u32;
    out.extend(at.to_le_bytes());
    for w in words {
        at += w.len() as u32;
        out.extend(at.to_le_bytes());
    }
    let cell = |v: &Vec<(u32, f32)>, i: usize| v.get(i).copied();
    for v in near {
        (0..k).for_each(|i| out.extend(cell(v, i).map_or(u32::MAX, |c| c.0).to_le_bytes()));
    }
    for v in near {
        out.extend((0..k).map(|i| cell(v, i).map_or(0, |c| (c.1.clamp(0.0, 1.0) * 255.0).round() as u8)));
    }
    words.iter().for_each(|w| out.extend(w.as_bytes()));
    let tmp = PathBuf::from(format!("{}.tmp", path.display()));
    std::fs::write(&tmp, out)?;
    std::fs::rename(&tmp, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_nearest_words_and_survives_a_bad_file() {
        let dir = std::env::temp_dir().join(format!("peeso_near_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let image = dir.join("a.hdc");
        // Three directions: "tea" and "brew" together, "stone" elsewhere.
        let text = "4 3\nbrew 1 0.1 0\nstone 0 0 1\ntea 1 0 0\nice_tea 0.9 0.3 0\n";
        let built = build(text.as_bytes(), |w| w != "ice tea", &path_of(&image), 2, 1).unwrap();
        assert_eq!((built.words, built.concepts), (4, 3));
        let near = Near::beside(&image);
        assert_eq!(near.of("tea")[0].0, "brew");
        assert!(near.of("tea")[0].1 > 0.98 && near.of("tea")[1].1 < 0.1);
        assert_eq!(near.of("ice tea")[0].0, "brew", "a word that is no concept still has neighbours");
        assert!(near.of("zorb").is_empty());
        std::fs::write(path_of(&image), b"PNEAR001 cut short").unwrap();
        assert!(Near::beside(&image).of("tea").is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
