//! Learns the fact spans (sentence skeletons per kind of frame) from the training pairs and
//! writes `spans.tsv`; with `--try FILE.jsonl` (lines with "frame" and a sentence field) it
//! reports how many of those sentences the phrase rules accept, and why the rest fail.
//!
//!     converse-spans --data DIR [--out DIR/spans.tsv] [--try FILE --field shown] [--show 20]

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{BufRead, BufReader};
use std::path::PathBuf;

use peeso_converse::spans::{Spans, read};
use peeso_converse::{Frame, Pair};

fn arg(args: &[String], name: &str) -> Option<String> {
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1).cloned())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().collect();
    let data = PathBuf::from(arg(&args, "--data").ok_or("--data DIR")?);
    let out = arg(&args, "--out").map_or_else(|| data.join("spans.tsv"), PathBuf::from);
    let mut spans = Spans::default();
    let (mut n, mut bad) = (0u32, 0u32);
    for l in BufReader::new(File::open(data.join("train.jsonl"))?).lines() {
        let Ok(p) = serde_json::from_str::<Pair>(&l?) else { continue };
        n += 1;
        if !read(&p.frame, &p.text).reasons.is_empty() {
            bad += 1;
        }
        spans.add(&p.frame, &p.text);
    }
    fs::write(&out, spans.to_tsv())?;
    println!("train pairs {n}, failing the phrase rules {bad}; wrote {}", out.display());
    let Some(t) = arg(&args, "--try") else { return Ok(()) };
    let field = arg(&args, "--field").unwrap_or_else(|| "text".into());
    let show: usize = arg(&args, "--show").and_then(|s| s.parse().ok()).unwrap_or(20);
    let (mut total, mut pass) = (0u32, 0u32);
    let mut why: BTreeMap<String, u32> = BTreeMap::new();
    let mut shown = 0;
    for l in BufReader::new(File::open(t)?).lines() {
        let v: serde_json::Value = serde_json::from_str(&l?)?;
        let Ok(f) = serde_json::from_value::<Frame>(v["frame"].clone()) else { continue };
        let Some(s) = v[field.as_str()].as_str() else { continue };
        total += 1;
        let r = read(&f, s);
        let mut reasons = r.reasons.clone();
        if reasons.is_empty() {
            reasons.extend(spans.unknown(&f, &r.skeleton).into_iter().map(|p| format!("unknown span: {p}")));
        }
        if reasons.is_empty() {
            pass += 1;
            continue;
        }
        for x in &reasons {
            *why.entry(x.split(':').next().unwrap_or("").to_string()).or_default() += 1;
        }
        if shown < show {
            shown += 1;
            println!("  FAIL {s}\n       {}", reasons.join("; "));
        }
    }
    println!("{pass}/{total} pass ({:.1}%)", 100.0 * f64::from(pass) / f64::from(total.max(1)));
    for (k, c) in why {
        println!("  {k}: {c}");
    }
    Ok(())
}
