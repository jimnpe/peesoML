//! `wonder learn`: reads the encoded training books in a fixed shuffled order and learns every
//! pair of consecutive paragraphs into the neuron transition memory and the comparison arm
//! (per-concept transition counts), fills the replay reservoir and logs per-concept prediction
//! error. Then it chooses each arm's carryover weight on a dev split of the training books,
//! logs it, and only then scores the held-out books against the baselines.
//!
//! Held-out books (a fixed `held_out_percent` by id hash) are never learned from, never enter
//! the reservoir, and are not counted in IDF. Dev books are not learned from either; they only
//! choose the carryover weights. Training fails if its peak memory goes over the budget.

use std::fmt::Write as _;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use super::carry;
use super::errors::ConceptErrors;
use super::evaluate::{Cleanup, Fitted, PredictorSummary, Sequence, score_sequences, sequence_of, summarize};
use super::neurons::{Ctx, Frozen, NeuronConfig, NeuronMemory};
use super::reservoir::{ReplayEntry, Reservoir};
use super::transition::{TransitionConfig, TransitionMemory};
use super::{check_memory, routing_kind};
use crate::encode::idf::ConceptIdf;
use crate::encode::memory::{ConceptMemory, VectorKind};
use crate::encode::store::read_encoded;
use crate::eval::report::encoded_ids;
use crate::eval::{is_held_out, splitmix};

/// Salt of the dev split (inside the training books).
pub const DEV_SALT: u64 = 0xDE5_0001;

#[derive(Clone, Copy, Debug)]
pub struct LearnOptions {
    pub held_out_percent: u64,
    /// Share of the training books set aside to choose the carryover weights.
    pub dev_percent: u64,
    pub seed: u64,
    /// Paragraphs of context kept with each replay entry.
    pub context_len: usize,
    pub top_k: usize,
    /// A prequential prediction (for the per-concept error log) every this many pairs.
    pub log_every: u64,
    /// Save and log after every this many training books (and at the end).
    pub checkpoint_books: usize,
    pub reservoir_capacity: usize,
    /// Concepts per error-log snapshot (most seen first).
    pub error_snapshot_top: usize,
    pub max_books: usize,
    pub transitions: TransitionConfig,
    pub neurons: NeuronConfig,
    /// Training fails when its peak resident memory goes over this.
    pub memory_budget_mb: f64,
}

impl Default for LearnOptions {
    fn default() -> Self {
        Self {
            held_out_percent: 5,
            dev_percent: 10,
            seed: 0x5E9_0003,
            context_len: 3,
            top_k: 10,
            log_every: 5,
            checkpoint_books: 10,
            reservoir_capacity: 4096,
            error_snapshot_top: 500,
            max_books: usize::MAX,
            transitions: TransitionConfig::default(),
            neurons: NeuronConfig::default(),
            memory_budget_mb: 1024.0,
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
    pub carry: PathBuf,
}

impl LearnPaths {
    pub fn new(root: &Path) -> Self {
        Self {
            overlay: root.join("wonder.hdc"),
            replay: root.join("replay.bin"),
            errors_log: root.join("concept_errors.tsv"),
            learn_log: root.join("learn_log.tsv"),
            transitions: root.join("transitions.bin"),
            carry: root.join("carry.tsv"),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Checkpoint {
    pub books: usize,
    pub pairs: u64,
    pub neurons: usize,
    pub splits: u64,
    pub merges: u64,
    pub neuron_bytes: usize,
    pub transition_entries: usize,
    pub peak_rss_mb: f64,
}

/// Carryover weights chosen on the dev split, with the mean dev similarity of every weight.
#[derive(Clone, Debug, Default)]
pub struct CarryChoice {
    pub neurons: f64,
    pub counts: f64,
    /// (weight, neurons dev similarity, counts dev similarity)
    pub table: Vec<(f64, f64, f64)>,
    pub dev_items: usize,
}

#[derive(Clone, Debug, Default)]
pub struct LearnReport {
    pub train_books: usize,
    pub dev_books: Vec<u32>,
    pub held_out_books: Vec<u32>,
    pub idf_paragraphs: u32,
    pub candidates: usize,
    pub routing_indexed: bool,
    pub neuron_cap: usize,
    pub neurons_start: usize,
    pub neurons: usize,
    pub neurons_peak: usize,
    pub splits: u64,
    pub merges: u64,
    pub carry: CarryChoice,
    pub held_items: usize,
    pub summary: Vec<PredictorSummary>,
    pub peak_rss_mb: f64,
    pub reservoir_len: usize,
    pub checkpoints: Vec<Checkpoint>,
}

const LOG_HEADER: &str = "books\tpairs\tneurons\tsplits\tmerges\tneuron_bytes\ttransition_entries\tpeak_rss_mb\n";

fn log_line(c: &Checkpoint) -> String {
    format!(
        "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{:.0}\n",
        c.books, c.pairs, c.neurons, c.splits, c.merges, c.neuron_bytes, c.transition_entries, c.peak_rss_mb
    )
}

/// The neurons and the comparison arm, learning side by side.
pub struct Learner {
    pub neurons: NeuronMemory,
    pub counts: TransitionMemory,
}

impl Learner {
    pub fn new(opts: &LearnOptions, concepts_total: usize, routing: VectorKind) -> Self {
        Self { neurons: NeuronMemory::new(opts.neurons, concepts_total, routing), counts: TransitionMemory::new(opts.transitions) }
    }

    pub fn learn_pair(&mut self, ctx: &Ctx<'_>, seq: &Sequence, t: usize) {
        self.neurons.learn(ctx, &seq.bags[t - 1], &seq.bags[t]);
        self.counts.learn(&seq.bags[t - 1], &seq.bags[t]);
    }
}

/// Chooses each arm's carryover weight on the dev sequences (mean similarity over
/// [`carry::GRID`]), streaming the predictions so memory stays flat.
pub fn choose_carry(ctx: &Ctx<'_>, cleanup: &Cleanup<'_>, frozen: &Frozen, counts: &TransitionMemory, dev: &[Sequence]) -> CarryChoice {
    let (mut tn, mut tc) = (carry::Tally::default(), carry::Tally::default());
    for seq in dev {
        for t in 1..seq.vectors.len() {
            let cur = &seq.bags[t - 1];
            let ns = frozen.transition_scores(ctx, cleanup, cur);
            tn.add(&carry::Parts::new(ctx.concepts, cur, ctx.idf, &ns), &seq.vectors[t]);
            let cs = counts.transition_scores(cur, ctx.idf, super::evaluate::COUNTS_READOUT);
            tc.add(&carry::Parts::new(ctx.concepts, cur, ctx.idf, &cs), &seq.vectors[t]);
        }
    }
    let ((wn, an), (wc, ac)) = (tn.choose(), tc.choose());
    CarryChoice { neurons: wn, counts: wc, table: an.iter().zip(&ac).map(|(a, b)| (a.0, a.1, b.1)).collect(), dev_items: tn.n }
}

/// `carry.tsv`: the dev table and the chosen weights, written before any held-out scoring.
pub fn write_carry(path: &Path, c: &CarryChoice, dev_books: &[u32]) -> io::Result<()> {
    let mut s = format!(
        "# carryover weights chosen on the dev split ({} books {:?}, {} predictions) before any held-out scoring\nweight\tneurons_dev_similarity\tcounts_dev_similarity\n",
        dev_books.len(), dev_books, c.dev_items
    );
    for (w, n, k) in &c.table {
        let _ = writeln!(s, "{w:.1}\t{n:.5}\t{k:.5}");
    }
    let _ = writeln!(s, "chosen\t{:.1}\t{:.1}", c.neurons, c.counts);
    fs::write(path, s)
}

/// Reads the chosen (neurons, counts) weights back from `carry.tsv`.
pub fn read_carry(path: &Path) -> io::Result<(f64, f64)> {
    let text = fs::read_to_string(path)?;
    let bad = || io::Error::new(io::ErrorKind::InvalidData, format!("{}: no chosen weights", path.display()));
    let line = text.lines().find(|l| l.starts_with("chosen\t")).ok_or_else(bad)?;
    let mut parts = line.split('\t').skip(1).map(str::parse::<f64>);
    match (parts.next(), parts.next()) {
        (Some(Ok(n)), Some(Ok(c))) => Ok((n, c)),
        _ => Err(bad()),
    }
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
    mut on_carry: impl FnMut(&CarryChoice),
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
    let (mut dev, fit): (Vec<u32>, Vec<u32>) =
        train.into_iter().partition(|&id| is_held_out(id, opts.seed ^ DEV_SALT, opts.dev_percent));
    dev.sort_unstable();
    let cleanup = Cleanup::new(memory, idf.document_frequencies().map(|(id, _)| id).collect());
    let routing = routing_kind(memory);
    let ctx = Ctx { concepts: memory, idf: &idf, routing };
    let load = |ids: &[u32]| -> io::Result<Vec<Sequence>> {
        ids.iter().map(|&id| Ok(sequence_of(memory, &idf, &read_encoded(encoded_dir, id)?))).collect()
    };
    let held_seqs = load(&held)?;
    let dev_seqs = load(&dev)?;
    for p in [&paths.errors_log, &paths.learn_log, &paths.carry] {
        let _ = fs::remove_file(p);
    }
    let _ = fs::remove_file(format!("{}.counters", paths.overlay.display())); // superposed-vector format
    fs::write(&paths.learn_log, LOG_HEADER)?;
    let mut learner = Learner::new(opts, cleanup.items.len(), routing);
    let mut report = LearnReport {
        train_books: fit.len(),
        dev_books: dev,
        held_out_books: held,
        idf_paragraphs: idf.paragraphs(),
        candidates: cleanup.items.len(),
        routing_indexed: routing == VectorKind::Indexed,
        neuron_cap: learner.neurons.cap,
        neurons_start: learner.neurons.len(),
        ..LearnReport::default()
    };
    let mut reservoir = Reservoir::new(opts.reservoir_capacity, opts.seed);
    let mut errors = ConceptErrors::default();

    for (n, &id) in fit.iter().enumerate() {
        let seq = sequence_of(memory, &idf, &read_encoded(encoded_dir, id)?);
        for t in 1..seq.vectors.len() {
            if learner.neurons.pairs.is_multiple_of(opts.log_every) {
                // Prequential (before learning this pair), from the comparison arm.
                errors.record(&seq.bags[t], &learner.counts.predict(&seq.bags[t - 1], &idf, opts.top_k));
            }
            learner.learn_pair(&ctx, &seq, t);
            let from = t.saturating_sub(opts.context_len);
            reservoir.offer(|| ReplayEntry {
                book: seq.book,
                next_index: seq.indices[t],
                context: seq.bags[from..t].to_vec(),
                next: seq.bags[t].clone(),
            });
        }
        let peak = check_memory(opts.memory_budget_mb)?;
        let books = n + 1;
        if books % opts.checkpoint_books == 0 || books == fit.len() {
            learner.neurons.freeze().save(&paths.overlay)?;
            reservoir.save(&paths.replay)?;
            learner.counts.save(&paths.transitions)?;
            errors.append_snapshot(&paths.errors_log, books, learner.neurons.pairs, opts.error_snapshot_top)?;
            let c = Checkpoint {
                books,
                pairs: learner.neurons.pairs,
                neurons: learner.neurons.len(),
                splits: learner.neurons.splits,
                merges: learner.neurons.merges,
                neuron_bytes: learner.neurons.footprint_bytes(),
                transition_entries: learner.counts.entries(),
                peak_rss_mb: peak,
            };
            OpenOptions::new().append(true).open(&paths.learn_log)?.write_all(log_line(&c).as_bytes())?;
            on_checkpoint(&c);
            report.checkpoints.push(c);
        }
    }

    // Carryover weights from the dev split, logged before the held-out books are scored.
    let started = std::time::Instant::now();
    let frozen = learner.neurons.freeze();
    report.neurons = learner.neurons.len();
    report.neurons_peak = learner.neurons.peak;
    report.splits = learner.neurons.splits;
    report.merges = learner.neurons.merges;
    let Learner { neurons, mut counts } = learner;
    drop(neurons); // training state (windows, vote totals) is no longer needed
    let choice = choose_carry(&ctx, &cleanup, &frozen, &counts, &dev_seqs);
    eprintln!("carryover chosen on {} dev predictions in {:.0} s", choice.dev_items, started.elapsed().as_secs_f64());
    write_carry(&paths.carry, &choice, &report.dev_books)?;
    on_carry(&choice);
    counts.cfg.carry = choice.counts as f32;
    frozen.save(&paths.overlay)?;
    counts.save(&paths.transitions)?;

    let fitted = Fitted { neurons: frozen, counts, idf: idf.clone(), carry_neurons: choice.neurons, carry_counts: choice.counts };
    report.carry = choice;
    let items = score_sequences(memory, &fitted, &cleanup, &held_seqs, opts.top_k, opts.seed);
    report.held_items = items.len();
    report.summary = summarize(&items, opts.top_k);
    report.peak_rss_mb = check_memory(opts.memory_budget_mb)?;
    report.reservoir_len = reservoir.entries.len();
    Ok(report)
}
