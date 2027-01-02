//! Hand-written replies, `data/converse/handwritten.tsv`: one pair per line, tab-separated:
//!
//! `reply  question  subject  relation  objects  confidence  extra  sentence  author  added`
//!
//! `author` and `added` (a date) say who wrote the line and when; they may be left off.
//! For a greeting, thanks, goodbye, sympathy or opener line only `reply`, `confidence` (`plain`) and
//! `sentence` matter: `greeting - - - - plain - Hi! What would you like to know? repo-admin 2026-12-21`.
//!
//! `-` leaves a field empty. `objects` are separated by `;`. `extra` is `yes`/`no` for
//! is-property questions, `other=<name>` for the second concept, `parent=<name>` for an
//! inherited answer, `said=<word>=<concept>` for a user's own word (`,` between several), and
//! `options=a;b` for a clarifying question.

use std::io;
use std::path::Path;

use crate::frame::{Confidence, Entity, Frame, Object, Question, ReplyType, Slang};

fn parse_enum<T: serde::de::DeserializeOwned>(s: &str) -> Option<T> {
    serde_json::from_value(serde_json::Value::String(s.to_string())).ok()
}

/// One line; `Err` names what is wrong.
pub fn parse_line(line: &str) -> Result<(Frame, String), String> {
    let f: Vec<&str> = line.split('\t').collect();
    if f.len() != 8 && f.len() != 10 {
        return Err(format!("expected 8 or 10 tab-separated fields, got {}", f.len()));
    }
    let opt = |s: &str| (s != "-" && !s.is_empty()).then(|| s.to_string());
    let reply: ReplyType = parse_enum(f[0]).ok_or("unknown reply type")?;
    let mut fr = Frame::social(reply);
    fr.question = match opt(f[1]) {
        Some(q) => parse_enum::<Question>(&q).ok_or("unknown question type")?,
        None => Question::None,
    };
    fr.subject = opt(f[2]).map(|name| Entity { name, sense: None });
    if let Some(r) = opt(f[3]) {
        let (r, inc) = r.strip_suffix("^-1").map_or((r.as_str(), false), |x| (x, true));
        storage_mmap::Relation::from_name(r).ok_or("unknown relation")?;
        fr.relation = Some(r.to_string());
        fr.incoming = inc;
    }
    fr.objects = opt(f[4])
        .map(|o| o.split(';').map(|n| Object { name: n.trim().to_string(), relation: None, via: None, via_relation: None, label: None }).collect())
        .unwrap_or_default();
    fr.confidence = parse_enum::<Confidence>(f[5]).ok_or("unknown confidence")?;
    for e in opt(f[6]).iter().flat_map(|e| e.split(',')) {
        match e.split_once('=') {
            _ if e == "yes" || e == "no" => fr.yes = Some(e == "yes"),
            Some(("other", v)) => fr.other = Some(Entity { name: v.to_string(), sense: None }),
            Some(("parent", v)) => fr.parent = Some(v.to_string()),
            Some(("said", v)) => {
                let (said, means) = v.split_once('=').ok_or("said=<word>=<concept>")?;
                fr.slang.push(Slang { said: said.to_string(), means: means.to_string() });
            }
            Some(("options", v)) => fr.options = v.split(';').map(str::to_string).collect(),
            _ => return Err(format!("unknown extra `{e}`")),
        }
    }
    let sentence = f[7].trim().to_string();
    if sentence.is_empty() {
        return Err("empty sentence".into());
    }
    Ok((fr, sentence))
}

/// The author named on a line (10-field lines), if any.
pub fn author(line: &str) -> Option<String> {
    let f: Vec<&str> = line.split('\t').collect();
    (f.len() == 10 && f[8] != "-" && !f[8].is_empty()).then(|| format!("{} ({})", f[8], f[9]))
}

/// A line's licence: ours, unless its credit names the dataset it was taken from and that
/// dataset's licence.
pub fn licence(author: Option<&str>) -> &'static str {
    let taken = author.is_some_and(|a| ["(CC BY", "(Apache"].iter().any(|l| a.contains(l)));
    if taken { "as credited" } else { "AGPL-3.0 (peesoML, hand-written)" }
}

/// A hand-written social line for this kind of reply, picked at random (`seed`): until there
/// are `mix::SOCIAL_MIN` of them, greetings, thanks, goodbyes, sympathy and openers come from here and
/// not from the conversational engine.
pub fn pick_social(lines: &[(Frame, String)], reply: ReplyType, seed: u64) -> Option<&str> {
    let pool: Vec<&str> = lines.iter().filter(|(f, _)| f.reply == reply).map(|(_, s)| s.as_str()).collect();
    (!pool.is_empty()).then(|| pool[crate::phrasing::Rng::new(seed).below(pool.len())])
}

pub fn load(path: &Path) -> io::Result<Vec<(Frame, String)>> {
    let text = std::fs::read_to_string(path)?;
    let mut out = Vec::new();
    for (n, line) in text.lines().enumerate() {
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        let pair = parse_line(line).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, format!("{}:{}: {e}", path.display(), n + 1)))?;
        out.push(pair);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_lines() {
        let (f, s) = parse_line("answer\tused_for\tcomputer\tUsedFor\twork;games\tplain\tsaid=rig=computer\tYour rig is for work and games.").unwrap();
        assert_eq!((f.objects.len(), f.slang[0].said.as_str(), s.as_str()), (2, "rig", "Your rig is for work and games."));
        let (f, _) = parse_line("greeting\t-\t-\t-\t-\tplain\t-\tHi!").unwrap();
        assert_eq!((f.reply, f.question), (ReplyType::Greeting, Question::None));
        assert!(parse_line("answer\twhat_is\tx\tNope\ty\tplain\t-\tX.").is_err());
        let line = "thanks\t-\t-\t-\t-\tplain\t-\tAny time.\trepo-admin\t2026-12-21";
        assert_eq!(author(line).as_deref(), Some("repo-admin (2026-12-21)"));
        assert!(licence(author(line).as_deref()).starts_with("AGPL"));
        assert_eq!(licence(Some("Taskmaster (CC BY 4.0) (2026-12-23)")), "as credited");
        let lines = vec![parse_line(line).unwrap()];
        assert_eq!(pick_social(&lines, ReplyType::Thanks, 3), Some("Any time."));
        assert_eq!(pick_social(&lines, ReplyType::Greeting, 3), None);
    }
}
