//! `wonder anticheat-score`: per-item next-paragraph predictions of the neuron model, the
//! comparison arm and the baselines, one JSON line per item, for `anti_cheat/run.py`.
//!
//! The model is either the one `wonder learn` trained in a data directory (`--model-data`:
//! neurons, counts and carryover weights from its files; IDF refitted on that directory's
//! training books as `wonder learn` fits it) or a fresh one trained in memory on
//! `--train-encoded` books (the made-up language), with its carryover weights chosen on a dev
//! split of those books and its peak memory held to the budget.

use std::fmt::Write as _;
use std::io;
use std::path::Path;

use super::evaluate::{Cleanup, Fitted, Item, NAMES, Sequence, score_sequences, sequence_of};
use super::neurons::{Ctx, Frozen};
use super::train::{DEV_SALT, LearnOptions, LearnPaths, Learner, choose_carry, read_carry, refuse_pool};
use super::transition::TransitionMemory;
use super::{check_memory, routing_kind};
use crate::encode::idf::ConceptIdf;
use crate::encode::memory::{ConceptMemory, VectorKind};
use crate::encode::store::read_encoded;
use crate::eval::is_held_out;
use crate::eval::report::encoded_ids;

/// Loads the model `wonder learn` wrote into `data` and refits its IDF.
pub fn load_trained(concepts: &ConceptMemory, data: &Path, opts: &LearnOptions) -> io::Result<Fitted> {
    let dir = data.join("encoded");
    let ids = encoded_ids(&dir)?;
    refuse_pool(&ids)?;
    let mut idf = ConceptIdf::default();
    for id in ids.into_iter().filter(|&id| !is_held_out(id, opts.seed, opts.held_out_percent)) {
        for p in read_encoded(&dir, id)?.paragraphs {
            idf.add_paragraph(&p.concepts);
        }
    }
    let paths = LearnPaths::new(data);
    let neurons = Frozen::load(&paths.overlay)?;
    if neurons.routing == VectorKind::Indexed && !concepts.has_indexed() {
        return Err(io::Error::other("the model routes by indexed vectors: put <image>.indexed.hdc next to the concept image"));
    }
    let (carry_neurons, carry_counts) = read_carry(&paths.carry)?;
    Ok(Fitted { neurons, counts: TransitionMemory::load(&paths.transitions)?, idf, carry_neurons, carry_counts })
}

/// Trains a fresh model in memory on the books in `dir` (dev split chooses carryover).
pub fn train_fresh(concepts: &ConceptMemory, dir: &Path, opts: &LearnOptions) -> io::Result<Fitted> {
    let books = encoded_ids(dir)?.into_iter().map(|id| read_encoded(dir, id)).collect::<io::Result<Vec<_>>>()?;
    let mut idf = ConceptIdf::default();
    for p in books.iter().flat_map(|b| &b.paragraphs) {
        idf.add_paragraph(&p.concepts);
    }
    let cleanup = Cleanup::new(concepts, idf.document_frequencies().map(|(id, _)| id).collect());
    let routing = routing_kind(concepts);
    let ctx = Ctx { concepts, idf: &idf, routing };
    let (dev, fit): (Vec<Sequence>, Vec<Sequence>) = books
        .iter()
        .map(|b| sequence_of(concepts, &idf, b))
        .partition(|s| is_held_out(s.book, opts.seed ^ DEV_SALT, opts.dev_percent));
    let mut learner = Learner::new(opts, cleanup.items.len(), routing);
    for seq in &fit {
        for t in 1..seq.vectors.len() {
            learner.learn_pair(&ctx, seq, t);
        }
    }
    let frozen = learner.neurons.freeze();
    let choice = choose_carry(&ctx, &cleanup, &frozen, &learner.counts, &dev);
    let peak = check_memory(opts.memory_budget_mb)?;
    eprintln!("carryover: {}", choice.table.iter().map(|(w, n, c)| format!("{w:.1}: neurons {n:.4} counts {c:.4}")).collect::<Vec<_>>().join(", "));
    eprintln!(
        "trained {} books ({} dev), neurons {} (start {}, cap {}, splits {}, merges {}), carryover neurons {:.1} counts {:.1}, training peak {:.0} MB",
        fit.len(), dev.len(), learner.neurons.len(), opts.neurons.start.min(learner.neurons.cap), learner.neurons.cap,
        learner.neurons.splits, learner.neurons.merges, choice.neurons, choice.counts, peak
    );
    Ok(Fitted { neurons: frozen, counts: learner.counts, idf, carry_neurons: choice.neurons, carry_counts: choice.counts })
}

fn ids_json(ids: &[u64]) -> String {
    let parts: Vec<String> = ids.iter().map(u64::to_string).collect();
    format!("[{}]", parts.join(","))
}

/// One JSON line per item.
pub fn items_jsonl(items: &[Item]) -> String {
    let mut out = String::new();
    for it in items {
        let _ = write!(
            out,
            "{{\"book\":{},\"index\":{},\"previous_index\":{},\"actual\":{}",
            it.book, it.index, it.previous_index, ids_json(&it.actual)
        );
        for (name, p) in NAMES.iter().zip(&it.preds) {
            let _ = write!(out, ",\"{name}\":{{\"ids\":{},\"sim\":{:.6}}}", ids_json(&p.ids), p.sim);
        }
        out.push_str("}\n");
    }
    out
}

/// Every predicted paragraph of every book in `test_dir`, as JSON lines.
pub fn score_items(concepts: &ConceptMemory, model: &Fitted, test_dir: &Path, top_k: usize, seed: u64) -> io::Result<String> {
    let cleanup = Cleanup::new(concepts, model.idf.document_frequencies().map(|(id, _)| id).collect());
    let seqs = encoded_ids(test_dir)?
        .into_iter()
        .map(|id| Ok(sequence_of(concepts, &model.idf, &read_encoded(test_dir, id)?)))
        .collect::<io::Result<Vec<_>>>()?;
    Ok(items_jsonl(&score_sequences(concepts, model, &cleanup, &seqs, top_k, seed)))
}
