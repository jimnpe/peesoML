//! Hand-written replies, `data/mouth/handwritten.tsv`: one pair per line, tab-separated:
//!
//! `reply  question  subject  relation  objects  confidence  extra  sentence`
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
    if f.len() != 8 {
        return Err(format!("expected 8 tab-separated fields, got {}", f.len()));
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
    }
}
