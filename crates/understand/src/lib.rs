//! Understanding: getting what the user means from fixed rules, and where they fail from one
//! small linear classifier, without heavy work. Every part is plain text in, plain data out:
//!
//! - `question`: many wordings of the question types peesoML can answer, as general sentence
//!   shapes ("what do you use X for" → what X is used for).
//! - `talk`: greetings, thanks, goodbyes, moods, "I've got an idea", yes and no.
//! - `crisis`: signs that someone may be thinking of suicide or self-harm.
//! - `followup`: a ring buffer of the last five questions, so "it", "what about X?" and "and
//!   where?" resolve.
//! - `number`, `amount`, `when`: numbers, durations, units, dates and times.
//! - `guess`, `spans`: for lines the rules miss, a linear classifier's guess at the question, and
//!   the words that may name its concept.
//! - `sums`, `asknow`: sums, and questions for the clock ("what day is it").
//! - `missed`, `thoughts`: two local files, the questions it couldn't answer and the ones it
//!   promised to think about.
//!
//! The answerer calls these only when the exact path has no answer (follow-ups and small talk
//! excepted, which are a few string checks).

pub mod amount;
pub mod asknow;
pub mod calendar;
pub mod clock;
pub mod crisis;
pub mod day;
pub mod followup;
pub mod guess;
pub mod missed;
pub mod number;
pub mod question;
pub mod records;
pub mod shape;
pub mod spans;
pub mod store;
pub mod sums;
pub mod talk;
pub mod text;
pub mod thoughts;
pub mod token;
pub mod when;

pub use followup::{History, Resolved};
pub use question::{Kind, Question};
pub use talk::Act;
