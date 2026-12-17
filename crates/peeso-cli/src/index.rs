//! `index-concepts`: writes a similarity-preserving companion image for a compiled Cold
//! image. Node order, metadata and edges are copied unchanged; only the vectors are replaced
//! by codec-lang's random-indexing vectors. The atomic image is never modified, so exact
//! phrase lookup and the REPL keep using it.

use std::io;
use std::path::{Path, PathBuf};

use codec_lang::semantic::{IndexingConfig, random_index};
use storage_mmap::{HdcMmap, SUPERBLOCK_FLAG_READ_ONLY_BASE, write_hdc_file_with_flags};

/// `conceptnet.hdc` → `conceptnet.indexed.hdc`.
pub fn indexed_path(atomic: &Path) -> PathBuf {
    atomic.with_extension("indexed.hdc")
}

/// Builds the indexed companion of `input` at `out`. Returns the node count.
pub fn index_concepts(input: &Path, out: &Path, cfg: &IndexingConfig) -> io::Result<usize> {
    if input == out {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "refusing to overwrite the atomic image"));
    }
    let mmap = HdcMmap::open(input)?;
    let vectors = random_index(mmap.vectors(), |i| mmap.edges_for_node(i), cfg);
    write_hdc_file_with_flags(out, SUPERBLOCK_FLAG_READ_ONLY_BASE, &vectors, mmap.metas(), mmap.edges())?;
    Ok(vectors.len())
}
