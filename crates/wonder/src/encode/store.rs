//! Compact binary store of encoded books: `encoded/<id>.wenc`.
//!
//! Per paragraph it keeps only its index, detected chapter and the bag of concept ids with
//! counts (sorted by id, so word order is gone). No text, no positions within the paragraph:
//! the file cannot reproduce a passage.

use std::fs;
use std::io::{self, BufWriter, Read, Write};
use std::path::{Path, PathBuf};

const MAGIC: &[u8; 8] = b"WONDENC1";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EncodedParagraph {
    /// Index of the paragraph within the book (0-based, counting every kept paragraph).
    pub index: u32,
    pub chapter: Option<u32>,
    /// `(concept_id, count)`, ascending by concept id.
    pub concepts: Vec<(u64, u16)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EncodedBook {
    pub book_id: u32,
    pub paragraphs: Vec<EncodedParagraph>,
}

pub fn encoded_path(dir: &Path, id: u32) -> PathBuf {
    dir.join(format!("{id}.wenc"))
}

/// Writes the book atomically (temp file + rename).
pub fn write_encoded(dir: &Path, book: &EncodedBook) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    let path = encoded_path(dir, book.book_id);
    let tmp = path.with_extension("tmp");
    {
        let mut f = BufWriter::new(fs::File::create(&tmp)?);
        f.write_all(MAGIC)?;
        f.write_all(&book.book_id.to_le_bytes())?;
        f.write_all(&(book.paragraphs.len() as u32).to_le_bytes())?;
        for p in &book.paragraphs {
            f.write_all(&p.index.to_le_bytes())?;
            f.write_all(&p.chapter.unwrap_or(0).to_le_bytes())?;
            let n = u16::try_from(p.concepts.len()).unwrap_or(u16::MAX);
            f.write_all(&n.to_le_bytes())?;
            for (id, count) in p.concepts.iter().take(n as usize) {
                f.write_all(&id.to_le_bytes())?;
                f.write_all(&count.to_le_bytes())?;
            }
        }
        f.into_inner().map_err(io::IntoInnerError::into_error)?.sync_all()?;
    }
    fs::rename(tmp, path)
}

fn bad(msg: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, msg.to_string())
}

struct Cursor<'a>(&'a [u8]);

impl Cursor<'_> {
    fn take<const N: usize>(&mut self) -> io::Result<[u8; N]> {
        if self.0.len() < N {
            return Err(bad("truncated encoded book"));
        }
        let (head, rest) = self.0.split_at(N);
        self.0 = rest;
        Ok(head.try_into().expect("length checked"))
    }
    fn u16(&mut self) -> io::Result<u16> {
        self.take::<2>().map(u16::from_le_bytes)
    }
    fn u32(&mut self) -> io::Result<u32> {
        self.take::<4>().map(u32::from_le_bytes)
    }
    fn u64(&mut self) -> io::Result<u64> {
        self.take::<8>().map(u64::from_le_bytes)
    }
}

pub fn read_encoded(dir: &Path, id: u32) -> io::Result<EncodedBook> {
    let mut bytes = Vec::new();
    fs::File::open(encoded_path(dir, id))?.read_to_end(&mut bytes)?;
    let mut c = Cursor(&bytes);
    if &c.take::<8>()? != MAGIC {
        return Err(bad("not a wonder encoded book"));
    }
    let book_id = c.u32()?;
    let count = c.u32()? as usize;
    let mut paragraphs = Vec::with_capacity(count.min(1 << 20));
    for _ in 0..count {
        let index = c.u32()?;
        let chapter = Some(c.u32()?).filter(|&ch| ch != 0);
        let n = c.u16()? as usize;
        let mut concepts = Vec::with_capacity(n);
        for _ in 0..n {
            concepts.push((c.u64()?, c.u16()?));
        }
        paragraphs.push(EncodedParagraph { index, chapter, concepts });
    }
    Ok(EncodedBook { book_id, paragraphs })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips() {
        let dir = std::env::temp_dir().join("wonder_store_unit");
        let _ = fs::remove_dir_all(&dir);
        let book = EncodedBook {
            book_id: 7,
            paragraphs: vec![
                EncodedParagraph { index: 0, chapter: Some(2), concepts: vec![(5, 1), (u64::MAX, 3)] },
                EncodedParagraph { index: 1, chapter: None, concepts: vec![] },
            ],
        };
        write_encoded(&dir, &book).unwrap();
        assert_eq!(read_encoded(&dir, 7).unwrap(), book);
    }
}
