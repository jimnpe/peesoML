//! The fairness check on knowledge: usage labels on facts (slang, derogatory, slur, ...), the
//! group-stereotype quarantine, the user's "that's not right" flags and their review.
//!
//! Fixed rules over reviewable lists (`data/fairness/`). Nothing here edits a knowledge image:
//! the usage table, the flags and the review decisions are side files that answering reads,
//! and each can be deleted on its own.

pub mod build;
pub mod check;
pub mod groups;
pub mod labels;
pub mod pairs;
pub mod review;
pub mod safety;
pub mod usage;
pub mod wiktionary;
pub mod wording;
pub mod wordnet;

pub use groups::Groups;
pub use labels::{Label, LabelMap, Labels};
pub use usage::UsageTable;
pub use check::{Assessment, Check, Paths, Reason};
pub use review::{Flags, Reviewed};
pub use safety::SafetyNet;
pub use wording::Wording;
