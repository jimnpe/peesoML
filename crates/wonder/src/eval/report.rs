//! Runs the evaluation grid and formats the side-by-side report.

use std::fmt::Write as _;
use std::io;
use std::path::{Path, PathBuf};

use super::subjects::{BookSubjects, SubjectMetrics, SubjectSample, evaluate_subjects, sample_with_subjects};
use super::{Metrics, Sample, evaluate, is_held_out, sample_paragraphs};
use crate::encode::idf::ConceptIdf;
use crate::encode::memory::{ConceptMemory, VectorKind};
use crate::encode::store::{EncodedBook, read_encoded};
use crate::encode::vector::VectorConfig;

/// A family of vectors to compare: atomic, or one indexed image (rounds/weights variant).
pub struct Family<'a> {
    pub label: String,
    pub memory: &'a ConceptMemory,
    pub kind: VectorKind,
    /// Books encoded against this family's concept image.
    pub encoded_dir: &'a Path,
}

#[derive(Clone, Copy, Debug)]
pub struct EvalOptions {
    pub per_book: usize,
    pub held_out_percent: u64,
    pub seed: u64,
}

impl Default for EvalOptions {
    fn default() -> Self {
        Self { per_book: 40, held_out_percent: 50, seed: 0xE7A1 }
    }
}

#[derive(Clone, Debug)]
pub struct Row {
    pub family: String,
    pub neighbours: usize,
    pub idf: bool,
    pub tune: Metrics,
    pub held_out: Metrics,
    /// Held-out topic-by-subject numbers, when the catalog's subjects were given.
    pub held_out_subjects: Option<SubjectMetrics>,
    /// Best of its family on the tune set (by nearest-neighbour accuracy, then gap).
    pub selected: bool,
}

pub struct Report {
    /// Per encoded directory: (dir, tune books, held-out books, tune samples, held-out samples).
    pub splits: Vec<(PathBuf, usize, usize, usize, usize)>,
    pub rows: Vec<Row>,
}

/// Book ids with an encoded file in `dir`, ascending.
pub fn encoded_ids(dir: &Path) -> io::Result<Vec<u32>> {
    let mut ids: Vec<u32> = std::fs::read_dir(dir)?
        .filter_map(|e| e.ok()?.file_name().to_str()?.strip_suffix(".wenc")?.parse().ok())
        .collect();
    ids.sort_unstable();
    Ok(ids)
}

struct Split {
    idf: ConceptIdf,
    tune: Vec<Sample>,
    held: Vec<Sample>,
    held_subjects: Vec<SubjectSample>,
}

/// Splits one encoded directory into tune / held-out books (by id hash, so every directory
/// holding the same books splits them the same way) and fits IDF on the tune books only.
fn load_split(dir: &Path, opts: &EvalOptions, subjects: Option<&BookSubjects>) -> io::Result<(Split, usize, usize)> {
    let (mut tune_books, mut held_books): (Vec<EncodedBook>, Vec<EncodedBook>) = (Vec::new(), Vec::new());
    for id in encoded_ids(dir)? {
        let book = read_encoded(dir, id)?;
        if is_held_out(id, opts.seed, opts.held_out_percent) {
            held_books.push(book);
        } else {
            tune_books.push(book);
        }
    }
    let mut idf = ConceptIdf::default();
    for p in tune_books.iter().flat_map(|b| &b.paragraphs) {
        idf.add_paragraph(&p.concepts);
    }
    let tune = sample_paragraphs(&tune_books, opts.per_book, opts.seed);
    let held = sample_paragraphs(&held_books, opts.per_book, opts.seed);
    let held_subjects =
        subjects.map_or_else(Vec::new, |s| sample_with_subjects(&held_books, s, opts.per_book, opts.seed));
    Ok((Split { idf, tune, held, held_subjects }, tune_books.len(), held_books.len()))
}

/// Scores each family with neighbours ∈ {0, 3} × IDF ∈ {off, on} on its own encoded books,
/// and marks the best configuration per family on the tune set.
pub fn compare(families: &[Family<'_>], opts: &EvalOptions, subjects: Option<&BookSubjects>) -> io::Result<Report> {
    let mut splits: Vec<(PathBuf, Split)> = Vec::new();
    let mut report = Report { splits: Vec::new(), rows: Vec::new() };
    for fam in families {
        if !splits.iter().any(|(d, _)| d == fam.encoded_dir) {
            let (split, tb, hb) = load_split(fam.encoded_dir, opts, subjects)?;
            report.splits.push((fam.encoded_dir.to_path_buf(), tb, hb, split.tune.len(), split.held.len()));
            splits.push((fam.encoded_dir.to_path_buf(), split));
        }
        let split = &splits.iter().find(|(d, _)| d == fam.encoded_dir).expect("loaded above").1;
        let start = report.rows.len();
        for neighbours in [0, 3] {
            for use_idf in [false, true] {
                let cfg = VectorConfig { kind: fam.kind, neighbours, idf: use_idf.then_some(&split.idf) };
                report.rows.push(Row {
                    family: fam.label.clone(),
                    neighbours,
                    idf: use_idf,
                    tune: evaluate(fam.memory, &split.tune, &cfg),
                    held_out: evaluate(fam.memory, &split.held, &cfg),
                    held_out_subjects: subjects.map(|_| evaluate_subjects(fam.memory, &split.held_subjects, &cfg)),
                    selected: false,
                });
            }
        }
        let rows = &mut report.rows;
        let best = (start..rows.len())
            .max_by(|&a, &b| {
                let (x, y) = (&rows[a].tune, &rows[b].tune);
                x.nn_accuracy.total_cmp(&y.nn_accuracy).then(x.gap.total_cmp(&y.gap)).then(b.cmp(&a))
            })
            .expect("four configs per family");
        rows[best].selected = true;
    }
    Ok(report)
}

/// Markdown table: tune columns for selection, held-out columns for the verdict.
pub fn format_report(r: &Report) -> String {
    let mut s = String::new();
    for (dir, tb, hb, ts, hs) in &r.splits {
        let _ = writeln!(s, "{}: {tb} tune / {hb} held-out books; {ts} / {hs} sampled paragraphs.", dir.display());
    }
    let _ = writeln!(s);
    let _ = writeln!(
        s,
        "| vectors | +neighbours | IDF | picked on tune | tune NN acc | held-out same-chapter | held-out same-book other-chapter | held-out different-book | held-out gap | held-out NN acc | NN chance |"
    );
    let _ = writeln!(s, "|---|---|---|---|---|---|---|---|---|---|---|");
    for row in &r.rows {
        let h = &row.held_out;
        let _ = writeln!(
            s,
            "| {} | {} | {} | {} | {:.3} | {:.4} | {:.4} | {:.4} | {:+.4} | {:.3} | {:.3} |",
            row.family,
            row.neighbours,
            if row.idf { "yes" } else { "no" },
            if row.selected { "**yes**" } else { "" },
            row.tune.nn_accuracy,
            h.same_chapter_mean,
            h.same_book_other_chapter_mean,
            h.different_book_mean,
            h.gap,
            h.nn_accuracy,
            h.nn_chance,
        );
    }
    if let Some(first) = r.rows.iter().find_map(|row| row.held_out_subjects.as_ref()) {
        let _ = writeln!(
            s,
            "\nTopic by catalog subject (held-out books, different-book pairs only): {} books with subjects, {} of them share a main heading with another held-out book; {} paragraphs.\n",
            first.books, first.books_sharing, first.paragraphs
        );
        let _ = writeln!(s, "| vectors | +neighbours | IDF | same-subject pairs | same-subject mean | different-subject mean | subject gap | subject NN acc | NN chance |");
        let _ = writeln!(s, "|---|---|---|---|---|---|---|---|---|");
        for row in &r.rows {
            let Some(m) = &row.held_out_subjects else { continue };
            let _ = writeln!(
                s,
                "| {} | {} | {} | {} | {:.4} | {:.4} | {:+.4} | {:.3} | {:.3} |",
                row.family,
                row.neighbours,
                if row.idf { "yes" } else { "no" },
                m.same_subject_pairs,
                m.same_subject_mean,
                m.different_subject_mean,
                m.gap,
                m.nn_accuracy,
                m.nn_chance,
            );
        }
    }
    s
}
