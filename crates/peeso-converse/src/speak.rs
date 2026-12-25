//! The conversational engine end to end (Phase 3): route, then greedy decoding, then — only if greedy fails
//! the faithfulness check — beam search with up to 3 candidates, then chat's own template.
//! Decoding is constrained to the frame's required words. Every rejected sentence is kept
//! with its reasons, for the log.

use std::time::{Duration, Instant};

use candle_core::Result;
use serde::Serialize;

use crate::Frame;
use crate::check::Checker;
use crate::nn::batch::source;
use crate::nn::decode::{Options, decode, names};
use crate::nn::train::Loaded;
use crate::nn::vocab::detokenise;
use crate::required::required;
use crate::route::{Route, route};
use crate::names::NameTable;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Path {
    /// The greedy sentence passed.
    Greedy,
    /// Greedy failed; a beam candidate passed.
    Beam,
    /// No candidate passed: chat's template.
    Template,
    /// Out of time (greedy failed and beam could not finish within the budget): the template.
    Deadline,
    /// Never sent to the conversational engine (social, "I don't know", sensitive, credit, audit, memory).
    Bypass,
}

#[derive(Clone, Debug, Serialize)]
pub struct Rejection {
    pub stage: Path,
    pub sentence: String,
    pub reasons: Vec<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Spoken {
    /// With `{creditN}` markers still in place (see [`with_credit`]).
    pub text: String,
    pub path: Path,
    pub route: &'static str,
    pub rejections: Vec<Rejection>,
    /// Grammar flags on the sentence shown.
    pub flags: Vec<String>,
    pub ms: f64,
}

pub struct Speaker {
    pub loaded: Loaded,
    pub checker: Checker,
    /// Written forms and kinds of names (the data's `names.tsv`, kept with the model).
    pub names: NameTable,
    pub sensitive: Vec<Vec<String>>,
    pub beam: usize,
    /// Time for one answer, in ms (repo admin: 50).
    pub budget_ms: f64,
}

/// Beam 3 takes about this many times as long as greedy did on the same frame (Phase 3:
/// greedy p50 17 ms, beam path p50 110 ms including its greedy try).
pub const BEAM_COST: f64 = 4.0;

/// Decoding stops this long before the budget runs out, so the last step, the check and the
/// template still fit (at 50 ms without it, 76 of 2,000 answers took up to 1.8 ms more).
pub const MARGIN_MS: f64 = 3.0;

impl Speaker {
    /// The reply for `f`; `template` is chat's own sentence, used when the conversational engine is bypassed
    /// or fails.
    pub fn say(&mut self, f: &Frame, template: &str) -> Result<Spoken> {
        let t = Instant::now();
        let r = route(f, &self.sensitive);
        let mut out = Spoken { text: template.to_string(), path: Path::Bypass, route: route_name(r), rejections: Vec::new(), flags: Vec::new(), ms: 0.0 };
        if r != Route::Converse {
            out.ms = t.elapsed().as_secs_f64() * 1000.0;
            return Ok(out);
        }
        // Actions said as actions; then the frame as the network was trained on it: with each
        // name's kind.
        let mut said = f.clone();
        self.names.verbal(&mut said);
        let f = &said;
        let mut tagged = f.clone();
        self.names.annotate(&mut tagged);
        let src = source(&tagged);
        let req = required(f, &self.checker.rules);
        let shown_names = names(f, &self.names, &self.loaded.casing);
        // Hardly any training sentence is more than 20 tokens longer than its frame (0.3%); a
        // candidate still missing a required word stops there instead of running on.
        let max_len = (src.len() + 20).min(60);
        let mut tried: Vec<String> = Vec::new();
        let deadline = self.budget_ms.is_finite().then(|| t + Duration::from_secs_f64((self.budget_ms - MARGIN_MS).max(0.0) / 1000.0));
        for (stage, beam) in [(Path::Greedy, 1), (Path::Beam, self.beam)] {
            if stage == Path::Beam {
                // Beam only when it can finish in the time left; otherwise the template now.
                let spent = t.elapsed().as_secs_f64() * 1000.0;
                if self.budget_ms - spent < BEAM_COST * spent {
                    out.path = Path::Deadline;
                    out.ms = t.elapsed().as_secs_f64() * 1000.0;
                    return Ok(out);
                }
            }
            let found = decode(&self.loaded.model, &self.loaded.vocab, &src, &req, Options { beam, max_len, deadline, ..Default::default() })?;
            if found.is_empty() && deadline.is_some_and(|d| Instant::now() >= d) {
                out.path = Path::Deadline;
                out.ms = t.elapsed().as_secs_f64() * 1000.0;
                return Ok(out);
            }
            for words in found {
                let sentence = a_or_an(&detokenise(&words, &shown_names));
                if tried.contains(&sentence) {
                    continue;
                }
                tried.push(sentence.clone());
                let v = self.checker.check(f, &sentence);
                if v.ok() {
                    out.text = sentence;
                    out.path = stage;
                    out.flags = v.flags;
                    out.ms = t.elapsed().as_secs_f64() * 1000.0;
                    return Ok(out);
                }
                out.rejections.push(Rejection { stage, sentence, reasons: v.reasons });
            }
            if stage == Path::Greedy && out.rejections.is_empty() {
                // Greedy found no candidate with every required word.
                out.rejections.push(Rejection { stage, sentence: String::new(), reasons: vec!["no candidate kept every required word".into()] });
            }
        }
        out.path = Path::Template;
        out.ms = t.elapsed().as_secs_f64() * 1000.0;
        Ok(out)
    }
}

/// "a" or "an" by the sound of the next word ("a apple" → "an apple"); never adds or drops
/// one. The network picks the article before it has copied the word.
pub fn a_or_an(sentence: &str) -> String {
    let g = crate::grammar::Grammar::default();
    let words: Vec<&str> = sentence.split(' ').collect();
    let mut out: Vec<String> = Vec::with_capacity(words.len());
    for (i, w) in words.iter().enumerate() {
        let next = words.get(i + 1).map(|n| n.trim_matches(|c: char| !c.is_alphanumeric())).filter(|n| !n.is_empty());
        let fixed = match (*w, next) {
            ("a" | "an", Some(n)) => g.a_or_an(n).to_string(),
            ("A" | "An", Some(n)) => crate::phrasing::capitalise(g.a_or_an(n)),
            _ => w.to_string(),
        };
        out.push(fixed);
    }
    out.join(" ")
}

fn route_name(r: Route) -> &'static str {
    match r {
        Route::Converse => "converse",
        Route::HandWritten => "hand_written",
        Route::Template => "template",
    }
}

/// Puts the frame's credit labels at the `{creditN}` markers.
pub fn with_credit(text: &str, f: &Frame) -> String {
    let mut s = text.to_string();
    for (i, label) in f.credit_labels.iter().enumerate() {
        s = s.replace(&format!("{{credit{}}}", i + 1), label);
    }
    s
}
