//! Phase 2, `wonder encode`: maps each spooled paragraph to concepts in the Cold concept
//! images and stores only the concept bag. The spooled text is deleted as soon as its book
//! is encoded.
//!
//! Matching uses codec-lang's n-gram phrase encoder: runs of content words are tried
//! longest-first as exact 3-, 2- and 1-word concept phrases, then simple singular forms,
//! then a fuzzy single-word match above a similarity threshold. A paragraph's vector is the
//! majority bundle of its concepts' stored hypervectors and their strongest graph neighbours.

pub mod memory;
pub mod store;
pub mod tokens;
pub mod vocab;

use std::collections::BTreeMap;
use std::io;

use hdc_math::HyperVector10k;

use crate::fetch::DataPaths;
use crate::fetch::manifest::{BookStatus, Manifest};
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

/// Strongest graph neighbours added per matched concept when building a paragraph vector.
/// Distinct words (fish, crab, gull) have orthogonal vectors, so without one hop of spreading
/// activation through the concept graph (fish → sea, crab → sea) two paragraphs on the same
/// topic look unrelated unless they repeat the same words.
pub const DEFAULT_NEIGHBOURS: usize = 3;

/// The paragraph's hypervector: majority bundle of its distinct concepts' stored vectors plus
/// each concept's `DEFAULT_NEIGHBOURS` strongest excitatory neighbours. `None` when no
/// concept matched.
pub fn paragraph_vector(memory: &ConceptMemory, concepts: &[(u64, u16)]) -> Option<HyperVector10k> {
    paragraph_vector_with(memory, concepts, DEFAULT_NEIGHBOURS)
}

/// [`paragraph_vector`] with an explicit neighbour count (`0` = matched concepts only).
pub fn paragraph_vector_with(
    memory: &ConceptMemory,
    concepts: &[(u64, u16)],
    neighbours: usize,
) -> Option<HyperVector10k> {
    let mut vecs: Vec<HyperVector10k> = Vec::new();
    for (id, _) in concepts {
        let Some(v) = memory.vector(*id) else { continue };
        vecs.push(*v);
        for (n, _) in memory.neighbours(*id, neighbours) {
            if let Some(nv) = memory.vector(n) {
                vecs.push(*nv);
            }
        }
    }
    (!vecs.is_empty()).then(|| HyperVector10k::bundle(&vecs))
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EncodeStats {
    pub books: usize,
    pub paragraphs: usize,
    pub paragraphs_without_concepts: usize,
    pub concept_mentions: usize,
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
        drop(spooled);
        write_encoded(encoded_dir, &book)?;
        spool::discard_book(&paths.spool_dir, id)?;
        record.status = BookStatus::Encoded;
        manifest.append(record)?;
        stats.books += 1;
    }
    Ok(stats)
}
