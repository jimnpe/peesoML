//! Topic by catalog subject: do paragraphs from *different* books that share a Gutenberg
//! subject heading look more alike than paragraphs from books with no subject in common?
//!
//! Subjects come from the catalog's `Subjects` column (Library of Congress headings joined
//! by `; `). Only the main heading counts (the part before ` -- `), so "United States --
//! History -- Civil War" and "United States -- Politics" share the subject "united states".

use std::collections::HashMap;
use std::io::{self, Read};

use hdc_math::HyperVector10k;

use super::splitmix;
use crate::encode::memory::ConceptMemory;
use crate::encode::store::EncodedBook;
use crate::encode::vector::{VectorConfig, paragraph_vector_with};

/// Book id → interned main subject headings (sorted, deduplicated).
pub type BookSubjects = HashMap<u32, Vec<u32>>;

/// Main headings of one `Subjects` field, lowercased.
pub fn main_headings(field: &str) -> Vec<String> {
    let mut out: Vec<String> = field
        .split(';')
        .map(|s| s.split(" -- ").next().unwrap_or("").trim().to_lowercase())
        .filter(|s| !s.is_empty())
        .collect();
    out.sort();
    out.dedup();
    out
}

/// Reads subject headings for every book in the catalog CSV.
pub fn read_subjects<R: Read>(reader: R) -> io::Result<BookSubjects> {
    let mut csv = csv::ReaderBuilder::new().has_headers(true).flexible(true).from_reader(reader);
    let to_io = |e: csv::Error| io::Error::new(io::ErrorKind::InvalidData, e);
    let headers = csv.headers().map_err(to_io)?.clone();
    let col = |name: &str| {
        headers.iter().position(|h| h.trim() == name).ok_or_else(|| {
            io::Error::new(io::ErrorKind::InvalidData, format!("catalog is missing column {name}"))
        })
    };
    let (c_id, c_subj) = (col("Text#")?, col("Subjects")?);
    let mut intern: HashMap<String, u32> = HashMap::new();
    let mut out = BookSubjects::new();
    for record in csv.records() {
        let record = record.map_err(to_io)?;
        let Ok(id) = record.get(c_id).unwrap_or("").trim().parse::<u32>() else { continue };
        let mut ids: Vec<u32> = main_headings(record.get(c_subj).unwrap_or(""))
            .into_iter()
            .map(|h| {
                let next = intern.len() as u32;
                *intern.entry(h).or_insert(next)
            })
            .collect();
        ids.sort_unstable();
        if !ids.is_empty() {
            out.insert(id, ids);
        }
    }
    Ok(out)
}

fn share(a: &[u32], b: &[u32]) -> bool {
    a.iter().any(|x| b.binary_search(x).is_ok())
}

/// A sampled paragraph with its book's subjects (chapters are not needed here).
#[derive(Clone, Debug)]
pub struct SubjectSample {
    pub book: u32,
    pub subjects: Vec<u32>,
    pub concepts: Vec<(u64, u16)>,
}

/// Up to `per_book` paragraphs with concepts from each book that has subject headings.
pub fn sample_with_subjects(books: &[EncodedBook], subjects: &BookSubjects, per_book: usize, seed: u64) -> Vec<SubjectSample> {
    let mut out = Vec::new();
    for book in books {
        let Some(subj) = subjects.get(&book.book_id) else { continue };
        let mut keyed: Vec<_> = book
            .paragraphs
            .iter()
            .filter(|p| !p.concepts.is_empty())
            .map(|p| (splitmix(seed ^ (u64::from(book.book_id) << 32) ^ u64::from(p.index)), p))
            .collect();
        keyed.sort_by_key(|(k, _)| *k);
        for (_, p) in keyed.into_iter().take(per_book) {
            out.push(SubjectSample { book: book.book_id, subjects: subj.clone(), concepts: p.concepts.clone() });
        }
    }
    out
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct SubjectMetrics {
    pub books: usize,
    pub books_sharing: usize,
    pub paragraphs: usize,
    pub same_subject_pairs: usize,
    pub same_subject_mean: f64,
    pub different_subject_pairs: usize,
    pub different_subject_mean: f64,
    /// `same_subject_mean - different_subject_mean`.
    pub gap: f64,
    /// Share of paragraphs (with any same-subject paragraph in another book) whose nearest
    /// paragraph from another book shares a subject.
    pub nn_accuracy: f64,
    pub nn_chance: f64,
}

/// Compares only pairs from different books.
pub fn evaluate_subjects(memory: &ConceptMemory, samples: &[SubjectSample], cfg: &VectorConfig<'_>) -> SubjectMetrics {
    let rows: Vec<(&SubjectSample, HyperVector10k)> = samples
        .iter()
        .filter_map(|s| paragraph_vector_with(memory, &s.concepts, cfg).map(|v| (s, v)))
        .collect();
    let n = rows.len();
    let mut books: Vec<u32> = rows.iter().map(|r| r.0.book).collect();
    books.dedup();
    let sharing = books
        .iter()
        .filter(|&&b| {
            let s = &rows.iter().find(|r| r.0.book == b).expect("listed").0.subjects;
            rows.iter().any(|r| r.0.book != b && share(s, &r.0.subjects))
        })
        .count();
    let mut m = SubjectMetrics { books: books.len(), books_sharing: sharing, paragraphs: n, ..SubjectMetrics::default() };
    let (mut same_sum, mut diff_sum) = (0f64, 0f64);
    let mut best: Vec<(f32, usize)> = vec![(-1.0, usize::MAX); n];
    for i in 0..n {
        for j in i + 1..n {
            let (a, b) = (rows[i].0, rows[j].0);
            if a.book == b.book {
                continue;
            }
            let s = rows[i].1.similarity(&rows[j].1);
            if share(&a.subjects, &b.subjects) {
                same_sum += f64::from(s);
                m.same_subject_pairs += 1;
            } else {
                diff_sum += f64::from(s);
                m.different_subject_pairs += 1;
            }
            for (x, y) in [(i, j), (j, i)] {
                if s > best[x].0 || (s == best[x].0 && y < best[x].1) {
                    best[x] = (s, y);
                }
            }
        }
    }
    let mean = |sum: f64, count: usize| if count == 0 { 0.0 } else { sum / count as f64 };
    m.same_subject_mean = mean(same_sum, m.same_subject_pairs);
    m.different_subject_mean = mean(diff_sum, m.different_subject_pairs);
    m.gap = m.same_subject_mean - m.different_subject_mean;
    let (mut hits, mut chance, mut counted) = (0usize, 0f64, 0usize);
    for i in 0..n {
        let others: Vec<usize> = (0..n).filter(|&j| rows[j].0.book != rows[i].0.book).collect();
        let positives = others.iter().filter(|&&j| share(&rows[i].0.subjects, &rows[j].0.subjects)).count();
        if positives == 0 || best[i].1 == usize::MAX {
            continue;
        }
        counted += 1;
        chance += positives as f64 / others.len() as f64;
        if share(&rows[i].0.subjects, &rows[best[i].1].0.subjects) {
            hits += 1;
        }
    }
    if counted > 0 {
        m.nn_accuracy = hits as f64 / counted as f64;
        m.nn_chance = chance / counted as f64;
    }
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn main_headings_drop_subdivisions() {
        let h = main_headings("United States -- History -- Civil War, 1861-1865; Slavery -- United States; United States -- Politics");
        assert_eq!(h, vec!["slavery", "united states"]);
    }

    #[test]
    fn reads_subjects_column() {
        let csv = "Text#,Type,Issued,Title,Language,Authors,Subjects,LoCC,Bookshelves\n\
                   1,Text,x,A,en,B,\"Bees; Insects -- Behavior\",QL,\n\
                   2,Text,x,C,en,D,Insects,QL,\n\
                   3,Text,x,E,en,F,,QL,\n";
        let s = read_subjects(csv.as_bytes()).unwrap();
        assert_eq!(s.len(), 2);
        assert!(share(&s[&1], &s[&2]));
    }
}
