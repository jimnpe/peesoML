//! An OpenAI-compatible API for the home network: `GET /v1/models` and
//! `POST /v1/chat/completions`, also streamed. It knows HTTP, the message format, who may
//! connect and the audit trail. What is answered, and to whom a key belongs, is up to the
//! [`Peeso`] it is given (`peeso-cli serve`).

pub mod format;
pub mod home;
pub mod http;
pub mod serve;
pub mod trail;

use std::io;
use std::time::Duration;

/// The model name clients choose.
pub const MODEL: &str = "peeso";

/// Whose key a request came with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Who {
    pub account: String,
    /// The key's short id, never the key.
    pub key: String,
}

/// A message before the last, on one line. "" for one that isn't text.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Said {
    /// By peesoML, not by the user.
    pub peeso: bool,
    pub text: String,
}

/// What a request asks: the last message of the user, and the chat before it as the app has it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Asked {
    pub chat: Vec<Said>,
    pub line: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Answer {
    pub text: String,
    /// Where it comes from, for the extra field `sources`.
    pub sources: Vec<String>,
    /// Something may follow: ask [`Peeso::rest`].
    pub more: bool,
}

/// The side that answers.
pub trait Peeso: Send + Sync {
    /// Whose key this is, `None` for one that isn't (or no longer) valid.
    fn who(&self, key: &str) -> io::Result<Option<Who>>;
    fn answer(&self, who: &Who, asked: &Asked) -> io::Result<Answer>;
    /// What was found out since the answer, waiting at most `wait` for it.
    fn rest(&self, who: &Who, wait: Duration) -> Option<String>;
}
