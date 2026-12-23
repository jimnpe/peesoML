//! The conversational engine: a small CPU recurrent network that turns what peesoML has already decided (a
//! meaning frame) into a natural sentence. It never decides anything: the HDC memory picks
//! the facts, the confidence, the credit and whether to answer at all, and every sentence is
//! checked against the frame before anyone sees it (Phase 3).
//!
//! Phase 1: the meaning frame and the training pairs, from the decided
//! phrasing sources only (generated from the base graph and ConceptNet surface text, Simple
//! English Wikipedia lead sentences, OpenAssistant short replies, hand-written replies).
//! Never book text. Phase 2: the network (`nn`): a GRU pointer-generator in candle, CPU only.
//!
//! Depends on the HDC crates (`answer`, `online`, `storage-mmap`); none of them depends on it.

pub mod allowed;
pub mod check;
pub mod compare;
pub mod countability;
pub mod convo;
pub mod frame;
pub mod generate;
pub mod grammar;
pub mod handwritten;
pub mod mix;
pub mod names;
pub mod nn;
pub mod phrasing;
pub mod required;
pub mod route;
pub mod spans;
pub mod speak;
pub mod split;
pub mod surface;
pub mod usage;
pub mod wiki;
pub mod wikitext;

use serde::{Deserialize, Serialize};

pub use frame::Frame;

/// One training pair: a frame and a sentence that says exactly it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Pair {
    /// `graph`, `surface`, `simplewiki`, `oasst` or `handwritten`.
    pub source: String,
    pub licence: String,
    /// Credit the licence asks for (article title and URL for Wikipedia).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attribution: Option<String>,
    pub frame: Frame,
    pub text: String,
    /// What chat's templates say for the same frame (generated pairs only), for comparison.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub template: Option<String>,
}
