//! Part B: FlyHash shortlist + exact re-rank against brute-force Hamming search, on concept
//! cleanup (concept vectors) and paragraph nearest neighbours (paragraph bundles).
//!
//! The books are split exactly as `wonder learn` splits them: settings are chosen on queries
//! from the dev books, then one run on the held-out books reports the result. The anti-cheat
//! pool is never read (learn's refusal applies).

use std::fmt::Write as _;
use std::io;
use std::path::Path;
use std::time::Instant;

use hdc_math::HyperVector10k;

use super::config::FlyConfig;
use super::vectors::{BITS, FlyVectors, brute_nearest, index_bytes};
use super::Projection;
use crate::encode::idf::ConceptIdf;
use crate::encode::memory::ConceptMemory;
use crate::encode::store::read_encoded;
use crate::eval::is_held_out;
use crate::eval::report::encoded_ids;
use crate::sequence::evaluate::sequence_of;
use crate::sequence::train::{DEV_SALT, LearnOptions, refuse_pool};

pub struct Split {
    pub idf: ConceptIdf,
    pub fit: Vec<u32>,
    pub dev: Vec<u32>,
    pub held: Vec<u32>,
}

/// `wonder learn`'s split: held-out books, then a dev share of the training books.
pub fn split(encoded_dir: &Path, opts: &LearnOptions) -> io::Result<Split> {
    let ids = encoded_ids(encoded_dir)?;
    refuse_pool(&ids)?;
    let (held, train): (Vec<u32>, Vec<u32>) = ids.into_iter().partition(|&id| is_held_out(id, opts.seed, opts.held_out_percent));
    let mut idf = ConceptIdf::default();
    for &id in &train {
        for p in read_encoded(encoded_dir, id)?.paragraphs {
            idf.add_paragraph(&p.concepts);
        }
    }
    let (dev, fit) = train.into_iter().partition(|&id| is_held_out(id, opts.seed ^ DEV_SALT, opts.dev_percent));
    Ok(Split { idf, fit, dev, held })
}

/// Paragraph vectors of `books` (atomic + IDF, as Phase 3 builds them); with `limit`, an even
/// sample of at most that many.
pub fn paragraph_vectors(memory: &ConceptMemory, idf: &ConceptIdf, dir: &Path, books: &[u32], limit: usize) -> io::Result<Vec<HyperVector10k>> {
    let mut all = Vec::new();
    for &id in books {
        all.extend(sequence_of(memory, idf, &read_encoded(dir, id)?).vectors);
    }
    if all.len() > limit {
        let step = all.len() as f64 / limit as f64;
        all = (0..limit).map(|i| all[(i as f64 * step) as usize]).collect();
    }
    Ok(all)
}

pub struct VecRow {
    pub label: String,
    pub recall: f64,
    pub micros: f64,
    pub index_mb: f64,
    pub build_secs: f64,
    pub note: String,
}

/// Resident memory now, in MB.
pub fn rss_mb() -> f64 {
    std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|s| s.lines().find_map(|l| l.strip_prefix("VmRSS:")).and_then(|v| v.trim().trim_end_matches("kB").trim().parse::<f64>().ok()))
        .map_or(0.0, |kb| kb / 1024.0)
}

/// Brute force first, then each setup (config with its shortlist sizes). A setup whose index
/// would push resident memory over `budget_mb` is skipped and says so.
pub fn bench(items: &[&HyperVector10k], queries: &[HyperVector10k], setups: &[(FlyConfig, Vec<usize>)], k: usize, budget_mb: f64, store: Option<&Path>) -> io::Result<Vec<VecRow>> {
    let started = Instant::now();
    let truth: Vec<Vec<(u32, u32)>> = queries.iter().map(|q| brute_nearest(q, items, k)).collect();
    let brute_us = 1e6 * started.elapsed().as_secs_f64() / queries.len().max(1) as f64;
    let mut rows = vec![VecRow { label: format!("brute force ({} items)", items.len()), recall: 1.0, micros: brute_us, index_mb: 0.0, build_secs: 0.0, note: String::new() }];
    for (cfg, shortlists) in setups {
        let est = index_bytes(cfg, items.len()) as f64 / 1e6;
        let base = format!("{}x, {}%, {} inputs", cfg.expansion, cfg.active_percent, cfg.inputs);
        if rss_mb() + est > budget_mb {
            let note = format!("not built: index would be {est:.0} MB, over the {budget_mb:.0} MB budget");
            rows.push(VecRow { label: base, recall: f64::NAN, micros: f64::NAN, index_mb: est, build_secs: 0.0, note });
            continue;
        }
        let built = Instant::now();
        let proj = Projection::new(*cfg, BITS);
        let mut fly = FlyVectors::build(proj, items, 0);
        let build_secs = built.elapsed().as_secs_f64();
        let index_mb = fly.index.bytes() as f64 / 1e6;
        if let Some(path) = store {
            fly.index.save(path)?;
            fly.proj.save(&path.with_extension("flyproj"))?;
        }
        for &shortlist in shortlists {
            fly.shortlist = shortlist;
            let started = Instant::now();
            let got: Vec<Vec<(u32, u32)>> = queries.iter().map(|q| fly.nearest(q, |i| items[i as usize], k)).collect();
            let micros = 1e6 * started.elapsed().as_secs_f64() / queries.len().max(1) as f64;
            let recall = got.iter().zip(&truth).map(|(g, t)| g.iter().filter(|x| t.iter().any(|y| y.0 == x.0)).count() as f64 / t.len().max(1) as f64).sum::<f64>() / queries.len().max(1) as f64;
            let note = format!("{:.1}× brute-force time", micros / brute_us);
            rows.push(VecRow { label: format!("{base}, shortlist {shortlist}"), recall, micros, index_mb, build_secs, note });
        }
    }
    Ok(rows)
}

pub fn format_rows(title: &str, rows: &[VecRow]) -> String {
    let mut s = format!("\n{title}\n\n| search | recall@10 | µs per query | index MB | build s | note |\n|---|---|---|---|---|---|\n");
    for r in rows {
        let num = |x: f64, d: usize| if x.is_nan() { "-".to_string() } else { format!("{x:.d$}") };
        let _ = writeln!(s, "| {} | {} | {} | {:.0} | {:.1} | {} |", r.label, num(r.recall, 3), num(r.micros, 0), r.index_mb, r.build_secs, r.note);
    }
    s
}
