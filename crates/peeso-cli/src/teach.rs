use std::fs::File;
use std::io::{self, BufWriter, Error, ErrorKind, Write};
use std::path::{Path, PathBuf};

use codec_lang::LangRulePack;

use crate::hash_uri;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TaughtRule {
    pub concept_id: u64,
    pub cause: String,
    pub action: String,
    pub explanation: String,
    pub tokens: Vec<String>,
}

/// Parses `/teach <cause> -> <action>: <explanation>` into a structured rule.
pub fn parse_teach_spec(raw: &str) -> io::Result<TaughtRule> {
    let trimmed = raw.trim();
    let body = trimmed
        .strip_prefix("/teach")
        .or_else(|| trimmed.strip_prefix("teach"))
        .unwrap_or(trimmed)
        .trim();

    let (cause_raw, rhs) = body.split_once("->").ok_or_else(|| {
        Error::new(
            ErrorKind::InvalidInput,
            "expected `/teach <cause> -> <action>: <explanation>`",
        )
    })?;
    let (action_raw, expl_raw) = rhs.split_once(':').ok_or_else(|| {
        Error::new(
            ErrorKind::InvalidInput,
            "expected `: <explanation>` after `<action>`",
        )
    })?;

    let cause = cause_raw.trim().to_string();
    let action = action_raw.trim().to_string();
    let explanation = expl_raw.trim().to_string();
    if cause.is_empty() || action.is_empty() || explanation.is_empty() {
        return Err(Error::new(
            ErrorKind::InvalidInput,
            "cause, action, and explanation must all be non-empty",
        ));
    }

    let mut tokens: Vec<String> = cause
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.len() >= 3)
        .map(|w| w.to_ascii_lowercase())
        .collect();
    for w in action
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.len() >= 3)
    {
        let lw = w.to_ascii_lowercase();
        if !tokens.contains(&lw) {
            tokens.push(lw);
        }
    }
    if tokens.is_empty() {
        tokens.push(cause.to_ascii_lowercase());
    }

    let concept_id = hash_uri(&format!("personal:{cause}->{action}"));
    Ok(TaughtRule {
        concept_id,
        cause,
        action,
        explanation,
        tokens,
    })
}

pub fn personal_lang_path(personal_hdc_path: &Path) -> PathBuf {
    PathBuf::from(format!("{}.lang", personal_hdc_path.display()))
}

/// Persists taught personal bindings and realizations alongside `personal.hdc`.
pub fn save_personal_lang(personal_hdc_path: &Path, pack: &LangRulePack) -> io::Result<()> {
    let path = personal_lang_path(personal_hdc_path);
    let mut out = BufWriter::new(File::create(path)?);
    writeln!(out, "lang = \"en\"")?;

    let mut bindings: Vec<(&String, &String)> = pack.bindings.iter().collect();
    bindings.sort_by(|a, b| a.0.cmp(b.0));
    for (surf, canon) in bindings {
        writeln!(out, "bind \"{surf}\" -> \"{canon}\"")?;
    }

    for rule in &pack.realizations {
        let clean = rule.snippet.replace('"', "'");
        writeln!(
            out,
            "realize {} [{}] => \"{clean}\"",
            rule.concept_id, rule.target_lang
        )?;
    }
    out.flush()
}
