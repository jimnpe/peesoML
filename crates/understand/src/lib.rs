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
//! - `react`: short reactions ("ok", "not sure"), part of `talk`.
//! - `spelling`: stretched words ("hiii") and near-miss typos.
//! - `sums`, `asknow`: sums, and questions for the clock ("what day is it").
//! - `askday`, `holiday`, `moon`: questions about holidays, worked out by rule and country.
//! - `kind_asked`: "what cars does X make?", a question about X that names a kind of thing.
//! - `research`: "can you find out?", and names asked about outright ("who is X?").
//! - `missed`, `thoughts`: two local files, the questions it couldn't answer and the ones it
//!   promised to think about.
//!
//! The answerer calls these only when the exact path has no answer (follow-ups and small talk
//! excepted, which are a few string checks).

pub mod abuse;
pub mod amount;
pub mod askday;
pub mod asknow;
pub mod calendar;
pub mod clock;
pub mod crisis;
pub mod day;
pub mod followup;
pub mod guess;
pub mod holiday;
pub mod kind_asked;
pub mod lasting;
pub mod missed;
pub mod moon;
pub mod number;
pub mod question;
mod react;
pub mod pointing;
pub mod records;
pub mod report;
pub mod request;
pub mod research;
pub mod shape;
pub mod spans;
pub mod spelling;
pub mod store;
pub mod sums;
pub mod talk;
pub mod text;
pub mod thoughts;
pub mod token;
pub mod when;

pub use followup::{History, Resolved, TURNS};
pub use question::{Kind, Question};
pub use talk::Act;
