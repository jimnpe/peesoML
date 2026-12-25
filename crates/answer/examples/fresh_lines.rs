//! Answers each line of standard input as the first line of a conversation of its own, quickly:
//! `fresh_lines <personal> <seed> <dictionary> <lod> <pack> <conceptnet> …`. For trying a rule on many lines.
use std::io::{BufRead, Write, stdin, stdout};
use std::path::{Path, PathBuf};

fn main() -> std::io::Result<()> {
    let a: Vec<PathBuf> = std::env::args().skip(1).map(PathBuf::from).collect();
    let (almanacs, conceptnet) = a[5..].iter().cloned().partition(|p| p.extension().is_some_and(|e| e == "almanac"));
    let sources = answer::knowledge::Sources { seed: Some(a[1].clone()), dictionaries: vec![a[2].clone()], lod: vec![a[3].clone()], packs: vec![a[4].clone()], almanacs, conceptnet, ..Default::default() };
    let mut p = answer::Answerer::open_sources(&sources, Path::new("data/answer.lang"), &a[0], answer::Config::default())?;
    p.country = Some("US".into());
    // LIVE=1: every line is said, as when the conversation never stopped.
    let live = std::env::var_os("LIVE").is_some();
    for line in stdin().lock().lines() {
        let line = line?;
        // Earlier lines of the same conversation come first, each followed by a tab.
        let mut said: Vec<String> = line.split('\t').map(str::to_string).collect();
        let last = said.pop().unwrap_or_default();
        if live {
            p.new_conversation(&[], "")?;
            for l in &said {
                p.answer(l)?;
            }
        } else {
            p.new_conversation(&said, "")?;
        }
        let r = p.answer(&last)?;
        writeln!(stdout(), "> {line}\n{}", r.text)?;
    }
    Ok(())
}
