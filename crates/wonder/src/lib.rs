//! `wonder`: peesoML learns ideas from public-domain books by reading them.
//!
//! Part 1 builds reading and prediction in phases. Phase 1 is the corpus fetcher
//! ([`fetch`]). See `CONTRACT.md` for the crate's inputs, outputs and forbidden operations.

pub mod fetch;

pub use fetch::{DataPaths, FetchConfig, FetchStats, fetch_books, load_eligible};
