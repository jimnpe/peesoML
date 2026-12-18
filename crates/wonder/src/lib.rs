//! `wonder`: peesoML learns ideas from public-domain books by reading them.
//!
//! Part 1 builds reading and prediction in phases: the corpus fetcher ([`fetch`]) and
//! concept encoding ([`encode`]). See `CONTRACT.md` for the crate's inputs, outputs and
//! forbidden operations.

pub mod anticheat;
pub mod encode;
pub mod eval;
pub mod fetch;
pub mod flyhash;
pub mod inspect;
pub mod relate;
pub mod sequence;

pub use encode::memory::ConceptMemory;
pub use encode::idf::ConceptIdf;
pub use encode::memory::VectorKind;
pub use encode::vector::{VectorConfig, paragraph_vector, paragraph_vector_with};
pub use encode::{EncodeStats, encode_paragraph, encode_pending};
pub use fetch::{DataPaths, FetchConfig, FetchStats, fetch_books, load_eligible};
