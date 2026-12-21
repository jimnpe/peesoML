//! The conversational engine end to end (Phase 3): route, then greedy decoding, then — only if greedy fails
//! the faithfulness check — beam search with up to 3 candidates, then chat's own template.
//! Decoding is constrained to the frame's required words. Every rejected sentence is kept
//! with its reasons, for the log.

use std::time::Instant;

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
use crate::surface::Cased;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Path {
    /// The greedy sentence passed.
    Greedy,
    /// Greedy failed; a beam candidate passed.
    Beam,
    /// No candidate passed: chat's template.
    Template,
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
    pub cased: Cased,
    pub sensitive: Vec<Vec<String>>,
    pub beam: usize,
}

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
        let src = source(f);
        let req = required(f, &self.checker.rules);
        let shown_names = names(f, &self.cased, &self.loaded.casing);
        // Hardly any training sentence is more than 20 tokens longer than its frame (0.3%); a
        // candidate still missing a required word stops there instead of running on.
        let max_len = (src.len() + 20).min(60);
        let mut tried: Vec<String> = Vec::new();
        for (stage, beam) in [(Path::Greedy, 1), (Path::Beam, self.beam)] {
            for words in decode(&self.loaded.model, &self.loaded.vocab, &src, &req, Options { beam, max_len, ..Default::default() })? {
                let sentence = detokenise(&words, &shown_names);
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
