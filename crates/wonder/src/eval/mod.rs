//! `wonder eval`: does a paragraph vector capture topic?
//!
//! Positive pairs are paragraphs from the same chapter of the same book; negative pairs are
//! paragraphs from different books. Books are split into a tune set and a held-out set by a
//! hash of their id. Everything that could be tuned (which vector configuration wins, IDF
//! counts) is decided on the tune set only; the held-out numbers are reported untouched.

pub mod report;
pub mod subjects;

use hdc_math::HyperVector10k;

use crate::encode::memory::ConceptMemory;
use crate::encode::store::EncodedBook;
use crate::encode::vector::{VectorConfig, paragraph_vector_with};

/// One sampled paragraph: its labels and concept bag.
#[derive(Clone, Debug)]
pub struct Sample {
    pub book: u32,
    pub chapter: u32,
    pub concepts: Vec<(u64, u16)>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Metrics {
    pub paragraphs: usize,
    pub same_chapter_pairs: usize,
    pub same_chapter_mean: f64,
    /// Same book, different chapter: between the two, for context.
    pub same_book_other_chapter_mean: f64,
    pub different_book_pairs: usize,
    pub different_book_mean: f64,
    /// `same_chapter_mean - different_book_mean`.
    pub gap: f64,
    /// Share of paragraphs whose nearest other paragraph is from the same chapter.
    pub nn_accuracy: f64,
    /// Expected `nn_accuracy` if the nearest neighbour were picked at random.
    pub nn_chance: f64,
}

pub(crate) fn splitmix(mut z: u64) -> u64 {
    z = z.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// Whether a book belongs to the held-out set (`held_out_percent` of books, by id hash).
pub fn is_held_out(book_id: u32, seed: u64, held_out_percent: u64) -> bool {
    splitmix(seed ^ u64::from(book_id)) % 100 < held_out_percent
}

/// Up to `per_book` paragraphs per book that have a chapter and at least one concept, from
/// chapters with at least two such paragraphs (so every sample has a positive partner).
pub fn sample_paragraphs(books: &[EncodedBook], per_book: usize, seed: u64) -> Vec<Sample> {
    let mut out = Vec::new();
    for book in books {
        let usable: Vec<_> =
            book.paragraphs.iter().filter(|p| p.chapter.is_some() && !p.concepts.is_empty()).collect();
        let mut keyed: Vec<_> =
            usable.iter().map(|p| (splitmix(seed ^ (u64::from(book.book_id) << 32) ^ u64::from(p.index)), *p)).collect();
        keyed.sort_by_key(|(k, _)| *k);
        let mut picked: Vec<_> = keyed.into_iter().take(per_book).map(|(_, p)| p).collect();
        picked.sort_by_key(|p| p.index);
        let mut chapters: Vec<u32> = picked.iter().filter_map(|p| p.chapter).collect();
        chapters.sort_unstable();
        for p in picked {
            let ch = p.chapter.expect("filtered");
            if chapters.iter().filter(|&&c| c == ch).count() >= 2 {
                out.push(Sample { book: book.book_id, chapter: ch, concepts: p.concepts.clone() });
            }
        }
    }
    out
}

/// Scores one vector configuration over `samples`. Samples without a vector are skipped.
pub fn evaluate(memory: &ConceptMemory, samples: &[Sample], cfg: &VectorConfig<'_>) -> Metrics {
    let rows: Vec<(&Sample, HyperVector10k)> = samples
        .iter()
        .filter_map(|s| paragraph_vector_with(memory, &s.concepts, cfg).map(|v| (s, v)))
        .collect();
    let n = rows.len();
    let mut m = Metrics { paragraphs: n, ..Metrics::default() };
    let (mut same_sum, mut other_ch_sum, mut other_ch_n, mut diff_sum) = (0f64, 0f64, 0usize, 0f64);
    let mut best: Vec<(f32, usize)> = vec![(-1.0, usize::MAX); n];
    for i in 0..n {
        for j in i + 1..n {
            let s = rows[i].1.similarity(&rows[j].1);
            let (a, b) = (rows[i].0, rows[j].0);
            if a.book != b.book {
                diff_sum += f64::from(s);
                m.different_book_pairs += 1;
            } else if a.chapter == b.chapter {
                same_sum += f64::from(s);
                m.same_chapter_pairs += 1;
            } else {
                other_ch_sum += f64::from(s);
                other_ch_n += 1;
            }
            for (x, y) in [(i, j), (j, i)] {
                if s > best[x].0 || (s == best[x].0 && y < best[x].1) {
                    best[x] = (s, y);
                }
            }
        }
    }
    let mean = |sum: f64, count: usize| if count == 0 { 0.0 } else { sum / count as f64 };
    m.same_chapter_mean = mean(same_sum, m.same_chapter_pairs);
    m.same_book_other_chapter_mean = mean(other_ch_sum, other_ch_n);
    m.different_book_mean = mean(diff_sum, m.different_book_pairs);
    m.gap = m.same_chapter_mean - m.different_book_mean;
    if n > 1 {
        let same = |i: usize, j: usize| rows[i].0.book == rows[j].0.book && rows[i].0.chapter == rows[j].0.chapter;
        let hits = (0..n).filter(|&i| best[i].1 != usize::MAX && same(i, best[i].1)).count();
        m.nn_accuracy = hits as f64 / n as f64;
        let chance: f64 = (0..n).map(|i| (0..n).filter(|&j| j != i && same(i, j)).count() as f64 / (n - 1) as f64).sum();
        m.nn_chance = chance / n as f64;
    }
    m
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::encode::store::EncodedParagraph;

    #[test]
    fn held_out_split_is_stable_and_roughly_sized() {
        let held = (0..1000u32).filter(|&id| is_held_out(id, 7, 30)).count();
        assert!((250..350).contains(&held), "{held}");
        assert_eq!(is_held_out(42, 7, 30), is_held_out(42, 7, 30));
    }

    #[test]
    fn sampling_needs_a_same_chapter_partner() {
        let p = |index, chapter| EncodedParagraph { index, chapter, concepts: vec![(1, 1)] };
        let book = EncodedBook { book_id: 1, paragraphs: vec![p(0, Some(1)), p(1, Some(1)), p(2, Some(2)), p(3, None)] };
        let s = sample_paragraphs(&[book], 10, 0);
        assert_eq!(s.len(), 2);
        assert!(s.iter().all(|x| x.chapter == 1));
    }
}
