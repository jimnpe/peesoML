//! Required words: what a conversational-engine sentence must keep from its frame. Every name the frame
//! carries (subject, second concept, parent, objects and their in-between concepts, options,
//! in the user's own word where one is given), so every number too; each credit marker; and
//! the hedge, modal and negation words `data/converse/required.txt` asks for. Decoding accepts
//! only candidates that contain all of them, and the faithfulness check tests them again.

use std::io;
use std::path::Path;

use crate::Frame;
use crate::frame::{Confidence, Question};
use crate::nn::vocab::tokens;

/// One requirement: any one of these token sequences.
pub type Group = Vec<Vec<String>>;

/// The rules from `required.txt`: (condition, alternatives).
#[derive(Clone, Debug, Default)]
pub struct Rules(Vec<(String, Group)>);

impl Rules {
    pub fn parse(text: &str) -> Result<Self, String> {
        let mut out = Vec::new();
        for (n, line) in text.lines().enumerate() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let (when, alts) = line.split_once("=>").ok_or_else(|| format!("line {}: expected `<when> => a | b`", n + 1))?;
            let group: Group = alts.split('|').map(tokens).filter(|t| !t.is_empty()).collect();
            if group.is_empty() {
                return Err(format!("line {}: no alternatives", n + 1));
            }
            out.push((when.trim().to_string(), group));
        }
        Ok(Self(out))
    }

    pub fn load(path: &Path) -> io::Result<Self> {
        Self::parse(&std::fs::read_to_string(path)?).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, format!("{}: {e}", path.display())))
    }

    fn applies(when: &str, f: &Frame) -> bool {
        let conf = match f.confidence {
            Confidence::Plain => "plain",
            Confidence::Probably => "probably",
            Confidence::Unsure => "unsure",
            Confidence::NoneKnown => "none_known",
        };
        let rel = format!("{}{}", f.relation.as_deref().unwrap_or("-"), if f.incoming { "^-1" } else { "" });
        match when.split_once('=') {
            Some(("conf", c)) => c == conf,
            Some(("rel", r)) => r == rel && f.confidence != Confidence::NoneKnown,
            Some(("yes", "false")) => f.yes == Some(false),
            Some(("maybe", "true")) => f.maybe,
            _ => false,
        }
    }
}

/// Everything the sentence for `f` must contain.
pub fn required(f: &Frame, rules: &Rules) -> Vec<Group> {
    let mut out: Vec<Group> = Vec::new();
    // Every reply names its subject (repo admin, 2026-12-21), "not that I know of" too. A yes/no
    // reply names the subject and the asked property; its objects are the evidence.
    let names: Vec<&str> = match f.question {
        Question::IsProperty => f.subject.iter().chain(&f.other).map(|e| e.name.as_str()).collect(),
        _ => f.concepts(),
    };
    {
        for c in names {
            let t = tokens(f.say(c));
            if !t.is_empty() && !out.iter().any(|g| g[0] == t) {
                // The name, or the name with its last word in the plural ("both movies").
                let mut pl = t.clone();
                if let Some(last) = pl.last_mut() {
                    *last = plural(last);
                }
                out.push(if pl == t { vec![t] } else { vec![t, pl] });
            }
        }
    }
    for o in &f.objects {
        if let Some(l) = o.label {
            out.push(vec![vec![format!("{{credit{}}}", l + 1)]]);
        }
    }
    for (when, g) in &rules.0 {
        if Rules::applies(when, f) {
            out.push(g.clone());
        }
    }
    out
}

/// Whether `words` contains `seq` as consecutive words.
pub fn has(words: &[String], seq: &[String]) -> bool {
    !seq.is_empty() && words.windows(seq.len()).any(|w| w == seq)
}

/// The groups `words` does not satisfy.
pub fn missing<'a>(words: &[String], groups: &'a [Group]) -> Vec<&'a Group> {
    groups.iter().filter(|g| !g.iter().any(|alt| has(words, alt))).collect()
}

/// A regular English plural (only to accept "movies" for "movie"; irregular ones are not).
pub fn plural(w: &str) -> String {
    if w.ends_with('y') && !w.ends_with("ay") && !w.ends_with("ey") && !w.ends_with("oy") && !w.ends_with("uy") {
        format!("{}ies", &w[..w.len() - 1])
    } else if w.ends_with('s') || w.ends_with('x') || w.ends_with("ch") || w.ends_with("sh") {
        format!("{w}es")
    } else {
        format!("{w}s")
    }
}
