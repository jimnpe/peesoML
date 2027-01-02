//! Somebody saying that abuse, sexual violence or trafficking is happening to them or to someone
//! they know. Two readers: fixed phrases first (a safety list, reviewed by design), then a small
//! linear classifier that can only add. A question about the thing ("what is trafficking?") is no
//! such message.

mod model;
mod phrases;
mod words;

use crate::crisis::Who;

pub use model::{features, score, share};
pub use words::tokens;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Sex,
    Family,
    Trafficking,
    /// A child of one's own, or somebody else's: the help is for a worried adult.
    Concern,
    Child,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Disclosure {
    pub who: Who,
    /// The likeliest first; never empty, never more than two.
    pub kinds: Vec<Kind>,
    /// Plainly said. Else it may be read wrong, and the reply says so.
    pub clear: bool,
}

/// What `line` discloses, if anything.
pub fn read(line: &str) -> Option<Disclosure> {
    let w = tokens(line);
    if w.is_empty() || phrases::asks_about(&w) {
        return None;
    }
    let clear = match phrases::read(&w) {
        Some(clear) => clear,
        None if score(&w) > model::THRESHOLD => false,
        None => return None,
    };
    let (mut who, mut kinds) = (phrases::whose(&w), phrases::kinds(&w));
    // A child who is not the speaker is helped through an adult.
    let own = phrases::own_child(&w);
    if own || (who == Who::Other && kinds.contains(&Kind::Child)) {
        if own && !w.iter().any(|x| x == "me") {
            who = Who::Other;
        }
        kinds.retain(|k| *k != Kind::Child);
        kinds.insert(0, Kind::Concern);
        kinds.truncate(2);
    }
    Some(Disclosure { who, kinds, clear })
}

/// "This is happening to me", said after asking about abuse or trafficking.
pub fn this_to_me(line: &str, asked: &str) -> Option<Disclosure> {
    phrases::this_to_me(&tokens(line), &asked.to_lowercase())
}
