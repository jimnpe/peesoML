//! `wonder learn`: reads the encoded training books in a fixed shuffled order, learns every
//! context → next pair into the sequence memory, fills the replay reservoir, logs per-concept
//! prediction error, and scores held-out books against the baselines at checkpoints.
//!
//! Held-out books (a fixed `held_out_percent` by id hash) are never learned from, never enter
//! the reservoir, and are not counted in IDF.

use std::fmt::Write as _;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use super::errors::ConceptErrors;
use super::evaluate::{Cleanup, Predictors, Scores, Sequence, sequence_of};
use super::reservoir::{ReplayEntry, Reservoir};
use super::transition::{TransitionConfig, TransitionMemory};
use super::{SequenceMemory, context_vector};
use crate::encode::idf::ConceptIdf;
use crate::encode::memory::ConceptMemory;
use crate::encode::store::read_encoded;
use crate::eval::report::encoded_ids;
use crate::eval::{is_held_out, splitmix};

#[derive(Clone, Copy, Debug)]
pub struct LearnOptions {
    pub held_out_percent: u64,
    pub seed: u64,
    pub context_len: usize,
    pub top_k: usize,
    /// A prequential prediction (for the per-concept error log) every this many pairs.
    pub log_every: u64,
    /// Score the held-out books after every this many training books (and at the end).
    pub checkpoint_books: usize,
    pub reservoir_capacity: usize,
    /// Concepts per error-log snapshot (most seen first).
    pub error_snapshot_top: usize,
    pub max_books: usize,
    pub transitions: TransitionConfig,
}

impl Default for LearnOptions {
    fn default() -> Self {
        Self {
            held_out_percent: 5,
            seed: 0x5E9_0003,
            context_len: 3,
            top_k: 10,
            log_every: 5,
            checkpoint_books: 10,
            reservoir_capacity: 4096,
            error_snapshot_top: 500,
            max_books: usize::MAX,
            transitions: TransitionConfig::default(),
        }
    }
}

/// Files `wonder learn` owns, all inside the data directory and all safe to delete.
pub struct LearnPaths {
    pub overlay: PathBuf,
    pub replay: PathBuf,
    pub errors_log: PathBuf,
    pub learn_log: PathBuf,
    pub transitions: PathBuf,
}

impl LearnPaths {
    pub fn new(root: &Path) -> Self {
        Self {
            overlay: root.join("wonder.hdc"),
            replay: root.join("replay.bin"),
            errors_log: root.join("concept_errors.tsv"),
            learn_log: root.join("learn_log.tsv"),
            transitions: root.join("transitions.bin"),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Checkpoint {
    pub books: usize,
    pub pairs: u64,
    pub scores: Scores,
    /// Share of next-paragraph concepts found by the prequential (before-learning) predictions.
    pub prequential_recall: f64,
    pub transition_entries: usize,
    pub transition_bytes: usize,
}

#[derive(Clone, Debug, Default)]
pub struct LearnReport {
    pub train_books: usize,
    pub held_out_books: Vec<u32>,
    pub idf_paragraphs: u32,
    pub candidates: usize,
    pub reservoir_len: usize,
    pub checkpoints: Vec<Checkpoint>,
}

const LOG_HEADER: &str = "books\tpairs\tsteps\tmodel_raw_sim\tmodel_sim\trandom_sim\tfrequent_sim\tprevious_sim\tmodel_recall\trandom_recall\tfrequent_recall\tprevious_recall\tvs_random\tvs_random_se\tvs_frequent\tvs_frequent_se\tprequential_recall\ttransition_sim\tprevious_k_recall\ttransition_recall\ttransition_vs_previous\ttransition_vs_previous_se\ttransition_entries\ttransition_bytes\n";

fn log_line(c: &Checkpoint) -> String {
    let s = &c.scores;
    let mut l = String::new();
    let _ = writeln!(
        l,
        "{}\t{}\t{}\t{:.5}\t{:.5}\t{:.5}\t{:.5}\t{:.5}\t{:.4}\t{:.4}\t{:.4}\t{:.4}\t{:+.5}\t{:.5}\t{:+.5}\t{:.5}\t{:.4}\t{:.5}\t{:.4}\t{:.4}\t{:+.5}\t{:.5}\t{}\t{}",
        c.books, c.pairs, s.model.steps, s.model_raw.similarity(), s.model.similarity(), s.random.similarity(),
        s.frequent.similarity(), s.previous.similarity(), s.model.recall(), s.random.recall(), s.frequent.recall(),
        s.previous.recall(), s.vs_random.mean(), s.vs_random.std_err(), s.vs_frequent.mean(), s.vs_frequent.std_err(),
        c.prequential_recall, s.transition.similarity(), s.previous_k.recall(), s.transition.recall(),
        s.transition_vs_previous.mean(), s.transition_vs_previous.std_err(), c.transition_entries, c.transition_bytes
    );
    l
}

/// Training never reads an anti-cheat pool book.
pub fn refuse_pool(ids: &[u32]) -> io::Result<()> {
    match ids.iter().find(|&&id| crate::anticheat::is_pool(id)) {
        Some(id) => Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            format!("book {id} is in the anti-cheat pool (anti_cheat/pool.txt) and must never be trained on"),
        )),
        None => Ok(()),
    }
}

pub fn learn(
    memory: &ConceptMemory,
    encoded_dir: &Path,
    paths: &LearnPaths,
    opts: &LearnOptions,
    mut on_checkpoint: impl FnMut(&Checkpoint),
) -> io::Result<LearnReport> {
    let ids = encoded_ids(encoded_dir)?;
    refuse_pool(&ids)?;
    let (held, mut train): (Vec<u32>, Vec<u32>) =
        ids.into_iter().partition(|&id| is_held_out(id, opts.seed, opts.held_out_percent));
    train.sort_by_key(|&id| splitmix(opts.seed ^ 0xB00C ^ u64::from(id)));
    train.truncate(opts.max_books);

    let mut idf = ConceptIdf::default();
    for &id in &train {
        for p in read_encoded(encoded_dir, id)?.paragraphs {
            idf.add_paragraph(&p.concepts);
        }
    }
    let cleanup = Cleanup::new(memory, idf.document_frequencies().map(|(id, _)| id).collect());
    let frequent = idf.most_frequent(opts.top_k);
    let held_seqs: Vec<Sequence> =
        held.iter().map(|&id| Ok(sequence_of(memory, &idf, &read_encoded(encoded_dir, id)?))).collect::<io::Result<_>>()?;
    for p in [&paths.errors_log, &paths.learn_log] {
        let _ = fs::remove_file(p);
    }
    fs::write(&paths.learn_log, LOG_HEADER)?;
    let mut report = LearnReport {
        train_books: train.len(),
        held_out_books: held,
        idf_paragraphs: idf.paragraphs(),
        candidates: cleanup.items.len(),
        ..LearnReport::default()
    };
    let mut seq_memory = SequenceMemory::new(opts.context_len as u32);
    let mut transitions = TransitionMemory::new(opts.transitions);
    let mut reservoir = Reservoir::new(opts.reservoir_capacity, opts.seed);
    let mut errors = ConceptErrors::default();
    let (mut pre_hits, mut pre_total) = (0usize, 0usize);

    for (n, &id) in train.iter().enumerate() {
        let seq = sequence_of(memory, &idf, &read_encoded(encoded_dir, id)?);
        for t in 1..seq.vectors.len() {
            let from = t.saturating_sub(opts.context_len);
            let ctx = context_vector(&seq.vectors[from..t]).expect("t >= 1");
            if seq_memory.pairs.is_multiple_of(opts.log_every) {
                // Prequential (before learning this pair), from the Phase 3b transition model.
                let predicted = transitions.predict(&seq.bags[t - 1], &idf, opts.top_k);
                pre_total += seq.bags[t].len();
                pre_hits += predicted.iter().filter(|p| seq.bags[t].binary_search_by_key(*p, |c| c.0).is_ok()).count();
                errors.record(&seq.bags[t], &predicted);
            }
            seq_memory.learn(&ctx, &seq.vectors[t]);
            transitions.learn(&seq.bags[t - 1], &seq.bags[t]);
            reservoir.offer(|| ReplayEntry {
                book: seq.book,
                next_index: seq.indices[t],
                context: seq.bags[from..t].to_vec(),
                next: seq.bags[t].clone(),
            });
        }
        let books = n + 1;
        if books % opts.checkpoint_books == 0 || books == train.len() {
            seq_memory.save(&paths.overlay)?;
            reservoir.save(&paths.replay)?;
            transitions.save(&paths.transitions)?;
            let predictors = Predictors {
                memory, idf: &idf, cleanup: &cleanup, frequent: &frequent, transitions: &transitions,
                context_len: opts.context_len, top_k: opts.top_k, seed: opts.seed,
            };
            errors.append_snapshot(&paths.errors_log, books, seq_memory.pairs, opts.error_snapshot_top)?;
            let c = Checkpoint {
                books,
                pairs: seq_memory.pairs,
                scores: predictors.score(&seq_memory.vector(), &held_seqs),
                prequential_recall: pre_hits as f64 / pre_total.max(1) as f64,
                transition_entries: transitions.entries(),
                transition_bytes: transitions.footprint_bytes(),
            };
            OpenOptions::new().append(true).open(&paths.learn_log)?.write_all(log_line(&c).as_bytes())?;
            on_checkpoint(&c);
            report.checkpoints.push(c);
        }
    }
    report.reservoir_len = reservoir.entries.len();
    Ok(report)
}
