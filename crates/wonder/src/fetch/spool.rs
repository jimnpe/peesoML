//! Transient hand-off of paragraphs from the fetcher to the encoder.
//!
//! `spool/<id>.tsv` holds one paragraph per line as `chapter<TAB>text` (`-` when no chapter
//! was detected). The encoder deletes the file once the book is encoded, so this is the only
//! place book text ever touches disk, and only until it is read.

use std::collections::BTreeSet;
use std::fs;
use std::io::{self, BufRead, BufReader, Write};
use std::path::{Path, PathBuf};

use super::paragraphs::Paragraph;

pub fn spool_path(dir: &Path, id: u32) -> PathBuf {
    dir.join(format!("{id}.tsv"))
}

/// Number of distinct chapters detected in a book.
pub fn chapter_count(paras: &[Paragraph]) -> u32 {
    paras.iter().filter_map(|p| p.chapter).collect::<BTreeSet<_>>().len() as u32
}

/// Writes a book's paragraphs atomically (temp file + rename).
pub fn write_book(dir: &Path, id: u32, paras: &[Paragraph]) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    let path = spool_path(dir, id);
    let tmp = path.with_extension("tmp");
    {
        let mut f = io::BufWriter::new(fs::File::create(&tmp)?);
        for p in paras {
            let chapter = p.chapter.map_or_else(|| "-".to_string(), |c| c.to_string());
            writeln!(f, "{chapter}\t{}", p.text.replace(['\t', '\n'], " "))?;
        }
        f.into_inner().map_err(io::IntoInnerError::into_error)?.sync_all()?;
    }
    fs::rename(tmp, path)
}

/// Reads a spooled book back, one paragraph at a time.
pub fn read_book(dir: &Path, id: u32) -> io::Result<Vec<Paragraph>> {
    let reader = BufReader::new(fs::File::open(spool_path(dir, id))?);
    let mut out = Vec::new();
    for line in reader.lines() {
        let line = line?;
        let Some((chapter, text)) = line.split_once('\t') else { continue };
        out.push(Paragraph { chapter: chapter.parse().ok(), text: text.to_string() });
    }
    Ok(out)
}

/// Deletes a book's spool file (called by the encoder after encoding).
pub fn discard_book(dir: &Path, id: u32) -> io::Result<()> {
    match fs::remove_file(spool_path(dir, id)) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_and_discards() {
        let dir = std::env::temp_dir().join("wonder_spool_unit");
        let _ = fs::remove_dir_all(&dir);
        let paras = vec![
            Paragraph { chapter: Some(3), text: "First paragraph here.".into() },
            Paragraph { chapter: None, text: "Second\tparagraph.".into() },
        ];
        write_book(&dir, 42, &paras).unwrap();
        let back = read_book(&dir, 42).unwrap();
        assert_eq!(back[0], paras[0]);
        assert_eq!(back[1].text, "Second paragraph.");
        assert_eq!(chapter_count(&paras), 1);
        discard_book(&dir, 42).unwrap();
        assert!(!spool_path(&dir, 42).exists());
        discard_book(&dir, 42).unwrap();
    }
}
