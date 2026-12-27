//! The question behind an intent, and the words that name no concept of their own.

use understand::question::{Kind, Question};

use crate::Intent;

/// Words that name no concept of their own: the plain rules would look up the word itself.
pub(crate) const NO_CONCEPT: [&str; 18] =
    ["what", "it", "they", "them", "that", "those", "these", "you", "he", "she", "him", "her", "who", "me", "us", "we", "i", "this"];

/// The question behind an intent, when it is one follow-ups can lean on.
pub fn question_of(intent: &Intent) -> Option<Question> {
    let one = |k, x: &str| Some(Question::new(k, x, ""));
    match intent {
        Intent::WhatIs(x) => one(Kind::What, x),
        Intent::UsedFor(x) => one(Kind::UsedFor, x),
        Intent::Where(x) => one(Kind::Where, x),
        Intent::Effects(x) => one(Kind::Effects, x),
        Intent::CausesOf(x) => one(Kind::Causes, x),
        Intent::Opposite(x) => one(Kind::Opposite, x),
        Intent::WhatIf(x) => one(Kind::WhatIf, x),
        Intent::Why(x) => one(Kind::Why, x),
        Intent::IsProperty(x, y) => Some(Question::new(Kind::Property, x, y)),
        Intent::CommonGround(x, y) => Some(Question::new(Kind::Common, x, y)),
        _ => None,
    }
}
