//! Content levels, accounts and devices, and the 18+ confirmation (see `levels` and
//! `accounts`). No HDC dependency: chat and the conversational engine use it.

pub mod accounts;
pub mod keys;
mod exempt;
pub mod levels;
pub mod sha256;

pub use levels::{Allowance, Level, Lists};

/// SHA-256 of a clause file's text: the version a confirmation names.
pub fn clause_version(text: &str) -> String {
    sha256::hex(text.as_bytes())
}
