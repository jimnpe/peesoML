//! Phase 2, `wonder encode`: maps each spooled paragraph to concepts in the Cold concept
//! images and stores only the concept bag. The spooled text is deleted as soon as its book
//! is encoded.
//!
//! Matching uses codec-lang's n-gram phrase encoder: runs of content words are tried
//! longest-first as exact 3-, 2- and 1-word concept phrases, then simple singular forms,
//! then a fuzzy single-word match above a similarity threshold. Paragraph vectors are built
//! from the concept bag in `vector.rs`.

pub mod memory;
pub mod store;
pub mod tokens;
pub mod vector;
pub mod idf;
pub mod vocab;

use std::collections::BTreeMap;
use std::io;
use std::path::Path;

use crate::fetch::DataPaths;
use crate::fetch::manifest::{BookStatus, Manifest};
use crate::fetch::paragraphs::Paragraph;
use crate::fetch::spool;
use memory::ConceptMemory;
use store::{EncodedBook, EncodedParagraph, encoded_path, write_encoded};

/// Maps one paragraph to `(concept_id, count)` pairs, ascending by id.
pub fn encode_paragraph(memory: &mut ConceptMemory, text: &str) -> Vec<(u64, u16)> {
    let mut counts: BTreeMap<u64, u16> = BTreeMap::new();
    for run in tokens::content_runs(text) {
        let mut i = 0;
        while i < run.len() {
            let mut matched = None;
            for n in (2..=3).rev() {
                if i + n <= run.len()
                    && let Some(id) = memory.exact(&run[i..i + n].join(" "))
                {
                    matched = Some((id, n));
                    break;
                }
            }
            let (id, step) = match matched {
                Some((id, n)) => (Some(id), n),
                None => {
                    let word = &run[i];
                    let id = memory
                        .exact(word)
                        .or_else(|| tokens::singular_variants(word).iter().find_map(|w| memory.exact(w)))
                        .or_else(|| (word.chars().count() >= 4).then(|| memory.fuzzy(word)).flatten());
                    (id, 1)
                }
            };
            if let Some(id) = id {
                let c = counts.entry(id).or_insert(0);
                *c = c.saturating_add(1);
            }
            i += step;
        }
    }
    counts.into_iter().collect()
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EncodeStats {
    pub books: usize,
    pub paragraphs: usize,
    pub paragraphs_without_concepts: usize,
    pub concept_mentions: usize,
}

fn encode_book(memory: &mut ConceptMemory, id: u32, spooled: &[Paragraph], stats: &mut EncodeStats) -> EncodedBook {
    let mut book = EncodedBook { book_id: id, paragraphs: Vec::with_capacity(spooled.len()) };
    for (index, p) in spooled.iter().enumerate() {
        let concepts = encode_paragraph(memory, &p.text);
        stats.paragraphs += 1;
        stats.concept_mentions += concepts.iter().map(|(_, c)| *c as usize).sum::<usize>();
        if concepts.is_empty() {
            stats.paragraphs_without_concepts += 1;
        }
        book.paragraphs.push(EncodedParagraph { index: index as u32, chapter: p.chapter, concepts });
    }
    book.paragraphs.shrink_to_fit();
    book
}

/// For comparisons between concept images: encodes every `fetched` book into `out_dir`
/// **without** deleting its spool or touching the manifest, so a later `encode_pending`
/// against another image still has the text (and then deletes it as usual).
pub fn encode_preview(paths: &DataPaths, manifest: &Manifest, memory: &mut ConceptMemory, out_dir: &Path) -> io::Result<EncodeStats> {
    let mut pending: Vec<u32> =
        manifest.records().filter(|r| r.status == BookStatus::Fetched).map(|r| r.id).collect();
    pending.sort_unstable();
    let mut stats = EncodeStats::default();
    for id in pending {
        let spooled = spool::read_book(&paths.spool_dir, id)?;
        write_encoded(out_dir, &encode_book(memory, id, &spooled, &mut stats))?;
        stats.books += 1;
    }
    Ok(stats)
}

/// Encodes every book the manifest marks `fetched` (ascending id, at most `limit`), then
/// deletes its spool file and marks it `encoded`. `should_stop` is polled between books.
pub fn encode_pending(
    paths: &DataPaths,
    manifest: &mut Manifest,
    memory: &mut ConceptMemory,
    limit: usize,
    mut should_stop: impl FnMut() -> bool,
) -> io::Result<EncodeStats> {
    let encoded_dir = &paths.encoded_dir;
    let mut pending: Vec<u32> =
        manifest.records().filter(|r| r.status == BookStatus::Fetched).map(|r| r.id).collect();
    pending.sort_unstable();
    let mut stats = EncodeStats::default();
    for id in pending.into_iter().take(limit) {
        if should_stop() {
            break;
        }
        let mut record = manifest.get(id).cloned().expect("pending id is in manifest");
        let spooled = match spool::read_book(&paths.spool_dir, id) {
            Ok(p) => p,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                // Crashed after deleting the spool but before updating the manifest: if the
                // encoded file exists the work is done, otherwise fetch it again next run.
                record.status = if encoded_path(encoded_dir, id).exists() {
                    BookStatus::Encoded
                } else {
                    BookStatus::Failed
                };
                manifest.append(record)?;
                continue;
            }
            Err(e) => return Err(e),
        };
        let book = encode_book(memory, id, &spooled, &mut stats);
        drop(spooled);
        write_encoded(encoded_dir, &book)?;
        spool::discard_book(&paths.spool_dir, id)?;
        record.status = BookStatus::Encoded;
        manifest.append(record)?;
        stats.books += 1;
    }
    Ok(stats)
}
