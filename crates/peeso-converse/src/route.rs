//! Which replies may reach the conversational engine. Only answers, clarifying questions and yes/no replies
//! do; everything else bypasses it before any decoding:
//! - greetings, thanks, goodbyes, sympathy and openers: a hand-written line picked at random;
//! - "I don't know", acknowledgements, credit lines ("where did you learn that?"), audit
//!   replies and memory commands: chat's own template;
//! - anything on a sensitive topic (marked by chat, or naming a topic in
//!   `data/converse/sensitive.txt`): chat's own template.

use crate::Frame;
use crate::frame::ReplyType;
use crate::split::contains_phrase;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Route {
    Converse,
    /// A random hand-written line (`handwritten::pick_social`).
    HandWritten,
    /// Chat's template sentence, unchanged.
    Template,
}

/// Where the reply for `f` comes from; `sensitive` is the parsed `sensitive.txt`.
pub fn route(f: &Frame, sensitive: &[Vec<String>]) -> Route {
    match f.reply {
        ReplyType::Greeting | ReplyType::Thanks | ReplyType::Farewell | ReplyType::Sympathy | ReplyType::Opener => return Route::HandWritten,
        ReplyType::DontKnow | ReplyType::Ack | ReplyType::Credit | ReplyType::Audit | ReplyType::Memory => return Route::Template,
        ReplyType::Answer | ReplyType::Clarify => {}
    }
    let mut words: Vec<String> = Vec::new();
    for c in f.concepts() {
        words.extend(crate::split::words(c));
        words.push(String::new());
    }
    if f.sensitive || sensitive.iter().any(|t| contains_phrase(&words, t)) {
        return Route::Template;
    }
    Route::Converse
}
