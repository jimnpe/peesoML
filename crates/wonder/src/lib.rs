//! `wonder`: peesoML learns ideas from public-domain books by reading them.
//!
//! Part 1 builds reading and prediction in phases: the corpus fetcher ([`fetch`]) and
//! concept encoding ([`encode`]). See `CONTRACT.md` for the crate's inputs, outputs and
//! forbidden operations.

pub mod encode;
pub mod fetch;

pub use encode::memory::ConceptMemory;
pub use encode::{EncodeStats, encode_paragraph, encode_pending, paragraph_vector, paragraph_vector_with};
pub use fetch::{DataPaths, FetchConfig, FetchStats, fetch_books, load_eligible};
