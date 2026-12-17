//! Runs the evaluation grid and formats the side-by-side report.

use std::fmt::Write as _;
use std::io;

use super::{Metrics, Sample, evaluate, is_held_out, sample_paragraphs};
use crate::encode::idf::ConceptIdf;
use crate::encode::memory::{ConceptMemory, VectorKind};
use crate::encode::store::{EncodedBook, read_encoded};
use crate::encode::vector::VectorConfig;
use crate::fetch::DataPaths;
use crate::fetch::manifest::{BookStatus, Manifest};

/// A family of vectors to compare: atomic, or one indexed image (rounds/weights variant).
pub struct Family<'a> {
    pub label: String,
    pub memory: &'a ConceptMemory,
    pub kind: VectorKind,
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
    /// Best of its family on the tune set (by nearest-neighbour accuracy, then gap).
    pub selected: bool,
}

pub struct Report {
    pub tune_books: usize,
    pub held_out_books: usize,
    pub tune_samples: usize,
    pub held_out_samples: usize,
    pub rows: Vec<Row>,
}

/// Loads every encoded book, splits tune/held-out, fits IDF on tune books, and scores each
/// family with neighbours ∈ {0, 3} × IDF ∈ {off, on}.
pub fn compare(paths: &DataPaths, manifest: &Manifest, families: &[Family<'_>], opts: &EvalOptions) -> io::Result<Report> {
    let mut ids: Vec<u32> = manifest.records().filter(|r| r.status == BookStatus::Encoded).map(|r| r.id).collect();
    ids.sort_unstable();
    let (mut tune_books, mut held_books): (Vec<EncodedBook>, Vec<EncodedBook>) = (Vec::new(), Vec::new());
    for id in ids {
        let book = read_encoded(&paths.encoded_dir, id)?;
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
    let tune: Vec<Sample> = sample_paragraphs(&tune_books, opts.per_book, opts.seed);
    let held: Vec<Sample> = sample_paragraphs(&held_books, opts.per_book, opts.seed);

    let mut rows = Vec::new();
    for fam in families {
        let start = rows.len();
        for neighbours in [0, 3] {
            for use_idf in [false, true] {
                let cfg = VectorConfig { kind: fam.kind, neighbours, idf: use_idf.then_some(&idf) };
                rows.push(Row {
                    family: fam.label.clone(),
                    neighbours,
                    idf: use_idf,
                    tune: evaluate(fam.memory, &tune, &cfg),
                    held_out: evaluate(fam.memory, &held, &cfg),
                    selected: false,
                });
            }
        }
        let best = (start..rows.len())
            .max_by(|&a, &b| {
                let (x, y) = (&rows[a].tune, &rows[b].tune);
                x.nn_accuracy.total_cmp(&y.nn_accuracy).then(x.gap.total_cmp(&y.gap)).then(b.cmp(&a))
            })
            .expect("four configs per family");
        rows[best].selected = true;
    }
    Ok(Report {
        tune_books: tune_books.len(),
        held_out_books: held_books.len(),
        tune_samples: tune.len(),
        held_out_samples: held.len(),
        rows,
    })
}

/// Markdown table: tune columns for selection, held-out columns for the verdict.
pub fn format_report(r: &Report) -> String {
    let mut s = String::new();
    let _ = writeln!(
        s,
        "Books: {} tune / {} held out. Sampled paragraphs: {} tune / {} held out.\n",
        r.tune_books, r.held_out_books, r.tune_samples, r.held_out_samples
    );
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
    s
}
