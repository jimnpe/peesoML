//! Answers each line of standard input as the first line of a conversation of its own, quickly:
//! `fresh_lines <personal> <seed> <dictionary> <lod> <pack> <conceptnet> …`. For trying a rule on many lines.
use std::io::{BufRead, Write, stdin, stdout};
use std::path::{Path, PathBuf};

fn main() -> std::io::Result<()> {
    let a: Vec<PathBuf> = std::env::args().skip(1).map(PathBuf::from).collect();
    let sources = answer::knowledge::Sources { seed: Some(a[1].clone()), dictionaries: vec![a[2].clone()], lod: vec![a[3].clone()], packs: vec![a[4].clone()], conceptnet: a[5..].to_vec(), ..Default::default() };
    let mut p = answer::Answerer::open_sources(&sources, Path::new("data/answer.lang"), &a[0], answer::Config::default())?;
    p.country = Some("US".into());
    for line in stdin().lock().lines() {
        let line = line?;
        p.new_conversation(&[]);
        let r = p.answer(&line)?;
        writeln!(stdout(), "> {line}\n{}", r.text)?;
    }
    Ok(())
}
