//! `wonder fetch`: builds a local, resumable corpus of English public-domain books.
//!
//! Flow: offline CSV catalog + RDF rights → eligible ids → deterministic shuffle → for each
//! book not yet in the manifest: download from a mirror, strip boilerplate, split into
//! paragraphs, spool them for the encoder, and record the outcome in the manifest.
//!
//! The spool is transient: the encoder (phase 2) deletes each book's spool file as soon as
//! its paragraphs are encoded. Nothing else here stores book text.

pub mod catalog;
pub mod manifest;
pub mod paragraphs;
pub mod rights;
pub mod source;
pub mod spool;
pub mod strip;

use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use catalog::{CatalogEntry, PUBLIC_DOMAIN_USA, read_catalog};
use manifest::{BookStatus, Manifest, ManifestRecord};
use source::{BookSource, CATALOG_CSV_URL, HttpClient, RDF_ARCHIVE_URL};

/// Files under the wonder data directory.
#[derive(Clone, Debug)]
pub struct DataPaths {
    pub root: PathBuf,
    pub catalog_csv: PathBuf,
    pub public_domain_ids: PathBuf,
    pub manifest: PathBuf,
    pub spool_dir: PathBuf,
    pub encoded_dir: PathBuf,
}

impl DataPaths {
    pub fn new(root: &Path) -> Self {
        Self {
            root: root.to_path_buf(),
            catalog_csv: root.join("catalog/pg_catalog.csv"),
            public_domain_ids: root.join("catalog/public_domain_usa_ids.txt"),
            manifest: root.join("manifest.tsv"),
            spool_dir: root.join("spool"),
            encoded_dir: root.join("encoded"),
        }
    }
}

#[derive(Clone, Debug)]
pub struct FetchConfig {
    /// Most books to process (fetch, reject or mark missing) this run.
    pub limit: usize,
    /// Seed of the shuffled reading order.
    pub seed: u64,
    pub min_words: usize,
    /// Books larger than this are truncated (caps memory per book).
    pub max_book_bytes: u64,
}

impl Default for FetchConfig {
    fn default() -> Self {
        Self { limit: 50, seed: 0x5EED, min_words: paragraphs::DEFAULT_MIN_WORDS, max_book_bytes: 16 << 20 }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FetchStats {
    pub eligible: usize,
    pub already_done: usize,
    pub fetched: usize,
    pub missing: usize,
    pub rejected: usize,
    pub failed: usize,
    /// Anti-cheat pool books skipped (never fetched for training).
    pub held_for_anti_cheat: usize,
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// Deterministic Fisher-Yates shuffle (SplitMix64), so every run sees the same order.
pub fn shuffled(entries: &[CatalogEntry], seed: u64) -> Vec<&CatalogEntry> {
    let mut order: Vec<&CatalogEntry> = entries.iter().collect();
    let mut state = seed;
    let mut next = || {
        state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    };
    for i in (1..order.len()).rev() {
        let j = (next() % (i as u64 + 1)) as usize;
        order.swap(i, j);
    }
    order
}

/// Downloads the offline catalogs unless they are already cached (or `refresh` is set).
/// The RDF archive is streamed and reduced to a list of public-domain ids; it is never
/// written to disk.
pub fn ensure_catalogs(paths: &DataPaths, client: &mut HttpClient, refresh: bool) -> io::Result<()> {
    fs::create_dir_all(paths.catalog_csv.parent().unwrap_or(&paths.root))?;
    if refresh || !paths.catalog_csv.exists() {
        let tmp = paths.catalog_csv.with_extension("tmp");
        client
            .get(CATALOG_CSV_URL, |r| {
                let mut out = fs::File::create(&tmp)?;
                io::copy(&mut flate2::read::GzDecoder::new(r), &mut out)?;
                out.sync_all()
            })?
            .ok_or_else(|| io::Error::other("catalog CSV not found"))?;
        fs::rename(&tmp, &paths.catalog_csv)?;
    }
    if refresh || !paths.public_domain_ids.exists() {
        let ids = client
            .get(RDF_ARCHIVE_URL, |r| rights::scan_rdf_tar_bz2(r))?
            .ok_or_else(|| io::Error::other("RDF archive not found"))?;
        rights::save_ids(&paths.public_domain_ids, &ids)?;
    }
    Ok(())
}

/// Reads the cached catalogs and returns the English public-domain texts.
pub fn load_eligible(paths: &DataPaths) -> io::Result<Vec<CatalogEntry>> {
    let ids = rights::load_ids(&paths.public_domain_ids)?;
    let file: Box<dyn Read> = Box::new(fs::File::open(&paths.catalog_csv)?);
    read_catalog(file, &ids)
}

/// Processes up to `cfg.limit` books that the manifest has not finished, in shuffled order.
/// `should_stop` is polled between books so a caller can shut down cleanly.
pub fn fetch_books(
    entries: &[CatalogEntry],
    paths: &DataPaths,
    manifest: &mut Manifest,
    source: &mut dyn BookSource,
    cfg: &FetchConfig,
    mut should_stop: impl FnMut() -> bool,
) -> io::Result<FetchStats> {
    let mut stats = FetchStats { eligible: entries.len(), ..FetchStats::default() };
    let mut processed = 0;
    for entry in shuffled(entries, cfg.seed) {
        if crate::anticheat::is_pool(entry.id) {
            stats.held_for_anti_cheat += 1;
            continue;
        }
        if manifest.is_done(entry.id) {
            stats.already_done += 1;
            continue;
        }
        if processed >= cfg.limit || should_stop() {
            break;
        }
        processed += 1;
        fetch_entry(entry, paths, manifest, source, cfg, &mut stats)?;
    }
    Ok(stats)
}

/// Fetches one book into the spool and records it in the manifest.
fn fetch_entry(
    entry: &CatalogEntry,
    paths: &DataPaths,
    manifest: &mut Manifest,
    source: &mut dyn BookSource,
    cfg: &FetchConfig,
    stats: &mut FetchStats,
) -> io::Result<()> {
    let mut record = ManifestRecord {
        id: entry.id,
        status: BookStatus::Failed,
        paragraphs: 0,
        chapters: 0,
        bytes: 0,
        unix_time: now(),
        title: entry.title.clone(),
        authors: entry.authors.clone(),
        issued: entry.issued.clone(),
        rights: PUBLIC_DOMAIN_USA.to_string(),
    };
    match source.fetch_text(entry.id, cfg.max_book_bytes) {
        Err(e) => {
            eprintln!("wonder fetch: book {} failed, will retry next run: {e}", entry.id);
            stats.failed += 1;
        }
        Ok(None) => {
            record.status = BookStatus::Missing;
            stats.missing += 1;
        }
        Ok(Some(text)) => {
            record.bytes = text.len() as u64;
            let paras = strip::strip_boilerplate(&text)
                .map(|body| paragraphs::split_paragraphs(&body, cfg.min_words))
                .unwrap_or_default();
            drop(text);
            if paras.is_empty() {
                record.status = BookStatus::Rejected;
                stats.rejected += 1;
            } else {
                spool::write_book(&paths.spool_dir, entry.id, &paras)?;
                record.status = BookStatus::Fetched;
                record.paragraphs = paras.len() as u32;
                record.chapters = spool::chapter_count(&paras);
                stats.fetched += 1;
            }
        }
    }    manifest.append(record)
}

/// Anti-cheat only: fetches the listed pool books, in the given order, until `want` were
/// fetched. Pool books go to a separate data directory that `wonder learn` refuses.
pub fn fetch_pool_books(
    ids: &[u32],
    want: usize,
    entries: &[CatalogEntry],
    paths: &DataPaths,
    manifest: &mut Manifest,
    source: &mut dyn BookSource,
    cfg: &FetchConfig,
) -> io::Result<FetchStats> {
    let mut stats = FetchStats { eligible: ids.len(), ..FetchStats::default() };
    for id in ids {
        if stats.fetched >= want {
            break;
        }
        if !crate::anticheat::is_pool(*id) {
            return Err(io::Error::other(format!("book {id} is not in the anti-cheat pool")));
        }
        let Some(entry) = entries.iter().find(|e| e.id == *id) else {
            stats.missing += 1;
            continue;
        };
        fetch_entry(entry, paths, manifest, source, cfg, &mut stats)?;
    }
    Ok(stats)
}
