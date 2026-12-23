//! Understanding, Stage 1: getting what the user means from fixed rules, without learning and
//! without heavy work. Every part is plain text in, plain data out:
//!
//! - `question`: many wordings of the question types peesoML can answer, as general sentence
//!   shapes ("what do you use X for" → what X is used for).
//! - `talk`: greetings, thanks, goodbyes, moods, "I've got an idea", yes and no.
//! - `crisis`: signs that someone may be thinking of suicide or self-harm.
//! - `followup`: a ring buffer of the last five questions, so "it", "what about X?" and "and
//!   where?" resolve.
//! - `number`, `amount`, `when`: numbers, durations, units, dates and times.
//! - `missed`, `thoughts`: two local files, the questions it couldn't answer and the ones it
//!   promised to think about.
//!
//! The answerer calls these only when the exact path has no answer (follow-ups and small talk
//! excepted, which are a few string checks).

pub mod amount;
pub mod calendar;
pub mod clock;
pub mod crisis;
pub mod day;
pub mod followup;
pub mod missed;
pub mod number;
pub mod question;
pub mod shape;
pub mod store;
pub mod talk;
pub mod text;
pub mod thoughts;
pub mod token;
pub mod when;

pub use followup::{History, Resolved};
pub use question::{Kind, Question};
pub use talk::Act;
