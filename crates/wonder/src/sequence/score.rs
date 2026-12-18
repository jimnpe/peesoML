//! `wonder anticheat-score`: per-item next-paragraph predictions of the current model and the
//! three baselines, one JSON line per item, for `anti_cheat/run.py` to aggregate and judge.
//!
//! The model is either the trained overlay in a data directory (`--model-data`, IDF and
//! frequencies from that directory's training books, as `wonder learn` fits them) or a fresh
//! model trained in memory on `--train-encoded` books (the made-up language).

use std::fmt::Write as _;
use std::io;
use std::path::Path;

use hdc_math::HyperVector10k;

use super::evaluate::{Cleanup, Sequence, sequence_of, vector_config};
use super::train::{LearnOptions, refuse_pool};
use super::{SequenceMemory, context_vector};
use crate::encode::idf::ConceptIdf;
use crate::encode::memory::ConceptMemory;
use crate::encode::store::read_encoded;
use crate::encode::vector::paragraph_vector_with;
use crate::eval::report::encoded_ids;
use crate::eval::{is_held_out, splitmix};

/// The trained model and the statistics its predictions and baselines need.
pub struct Model {
    pub memory: SequenceMemory,
    pub idf: ConceptIdf,
}

/// Loads `<data>/wonder.hdc` and refits IDF on that directory's training books.
pub fn load_trained(data: &Path, opts: &LearnOptions) -> io::Result<Model> {
    let dir = data.join("encoded");
    let ids = encoded_ids(&dir)?;
    refuse_pool(&ids)?;
    let mut idf = ConceptIdf::default();
    for id in ids.into_iter().filter(|&id| !is_held_out(id, opts.seed, opts.held_out_percent)) {
        for p in read_encoded(&dir, id)?.paragraphs {
            idf.add_paragraph(&p.concepts);
        }
    }
    Ok(Model { memory: SequenceMemory::load(&data.join("wonder.hdc"))?, idf })
}

/// Trains a fresh model in memory on every book in `dir`.
pub fn train_fresh(concepts: &ConceptMemory, dir: &Path, context_len: usize) -> io::Result<Model> {
    let books = encoded_ids(dir)?.into_iter().map(|id| read_encoded(dir, id)).collect::<io::Result<Vec<_>>>()?;
    let mut idf = ConceptIdf::default();
    for p in books.iter().flat_map(|b| &b.paragraphs) {
        idf.add_paragraph(&p.concepts);
    }
    let mut memory = SequenceMemory::new(context_len as u32);
    for book in &books {
        let seq = sequence_of(concepts, &idf, book);
        for t in 1..seq.vectors.len() {
            let ctx = context_vector(&seq.vectors[t.saturating_sub(context_len)..t]).expect("t >= 1");
            memory.learn(&ctx, &seq.vectors[t]);
        }
    }
    Ok(Model { memory, idf })
}

fn ids_json(ids: &[u64]) -> String {
    let parts: Vec<String> = ids.iter().map(u64::to_string).collect();
    format!("[{}]", parts.join(","))
}

/// One JSON line per predicted paragraph of every book in `test_dir`.
pub fn score_items(
    concepts: &ConceptMemory,
    model: &Model,
    test_dir: &Path,
    top_k: usize,
    seed: u64,
) -> io::Result<String> {
    let idf = &model.idf;
    let cfg = vector_config(idf);
    let cleanup = Cleanup::new(concepts, idf.document_frequencies().map(|(id, _)| id).collect());
    let frequent = idf.most_frequent(top_k);
    let bag_vec = |ids: &[u64]| -> Option<HyperVector10k> {
        let bag: Vec<(u64, u16)> = ids.iter().map(|&id| (id, 1)).collect();
        paragraph_vector_with(concepts, &bag, &cfg)
    };
    let sim = |v: Option<HyperVector10k>, actual: &HyperVector10k| v.map_or(0.5, |v| v.similarity(actual));
    let frequent_vec = bag_vec(&frequent);
    let mv = model.memory.vector();
    let context_len = model.memory.context_len as usize;
    let mut out = String::new();
    let mut step = 0u64;
    for id in encoded_ids(test_dir)? {
        let seq: Sequence = sequence_of(concepts, idf, &read_encoded(test_dir, id)?);
        for t in 1..seq.vectors.len() {
            step += 1;
            let actual = &seq.vectors[t];
            let ctx = context_vector(&seq.vectors[t.saturating_sub(context_len)..t]).expect("t >= 1");
            let model_ids = cleanup.top(&SequenceMemory::predict(&mv, &ctx), top_k);
            let n = cleanup.items.len().max(1) as u64;
            let random: Vec<u64> =
                (0..top_k as u64).map(|i| cleanup.items[(splitmix(seed ^ (step << 8) ^ i) % n) as usize].0).collect();
            let prev: Vec<u64> = seq.bags[t - 1].iter().map(|c| c.0).collect();
            let mut prev_top = prev.clone();
            prev_top.sort_by(|a, b| idf.weight(*b).total_cmp(&idf.weight(*a)).then(a.cmp(b)));
            prev_top.truncate(top_k);
            let actual_ids: Vec<u64> = seq.bags[t].iter().map(|c| c.0).collect();
            let _ = writeln!(
                out,
                "{{\"book\":{},\"index\":{},\"previous_index\":{},\"actual\":{},\"model\":{{\"ids\":{},\"sim\":{:.6}}},\"random\":{{\"ids\":{},\"sim\":{:.6}}},\"most_frequent\":{{\"ids\":{},\"sim\":{:.6}}},\"repeat_previous\":{{\"ids\":{},\"sim\":{:.6}}},\"repeat_previous_top10\":{{\"ids\":{},\"sim\":{:.6}}}}}",
                seq.book, seq.indices[t], seq.indices[t - 1], ids_json(&actual_ids),
                ids_json(&model_ids), sim(bag_vec(&model_ids), actual),
                ids_json(&random), sim(bag_vec(&random), actual),
                ids_json(&frequent), sim(frequent_vec, actual),
                ids_json(&prev), seq.vectors[t - 1].similarity(actual),
                ids_json(&prev_top), sim(bag_vec(&prev_top), actual),
            );
        }
    }
    Ok(out)
}
