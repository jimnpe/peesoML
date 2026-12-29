//! `peeso-cli compile-dictionary`: one dictionary file from Open English WordNet, Princeton
//! WordNet or the English Wiktionary dump.

use std::io;
use std::path::Path;

use dictionary::{to_text, wiktionary, wordnet};
use fairness::labels::LabelMap;
use fairness::wiktionary::open_dump;

pub const USAGE: &str = "  peeso-cli compile-dictionary --wordnet <folder> --name \"Open English WordNet 2026 (CC BY 4.0)\" [--princeton <WordNet 3.0 folder>] --out english.dict   (then chat --dictionary english.dict)
  peeso-cli compile-dictionary --wiktionary enwiktionary-latest-pages-articles.xml.bz2 --out wiktionary.dict   (CC BY-SA 4.0; about 1.7 GB to download first)";

const WIKTIONARY: &str = "English Wiktionary (CC BY-SA 4.0)";

pub fn run(args: &[String]) -> io::Result<()> {
    let get = |flag: &str| args.iter().position(|a| a == flag).and_then(|i| args.get(i + 1));
    let usage = || io::Error::new(io::ErrorKind::InvalidInput, format!("usage:\n{USAGE}"));
    let out = Path::new(get("--out").ok_or_else(usage)?);
    let labels = LabelMap::load(Path::new(get("--labels").map_or("data/fairness/usage-labels.tsv", |l| l)))?;
    let (credit, note, senses) = match (get("--wordnet"), get("--wiktionary")) {
        (Some(dir), None) => (get("--name").ok_or_else(usage)?.as_str(), "Definitions quoted from WordNet, examples left out. Derived from Princeton WordNet, whose 3.0 release gives the use counts and usage labels.", wordnet::read(Path::new(dir), Path::new(get("--princeton").unwrap_or(dir)), &labels)?),
        (None, Some(dump)) => (WIKTIONARY, "Definitions by Wiktionary contributors, https://en.wiktionary.org, markup removed. This file is a derived work under CC BY-SA 4.0.", wiktionary::read(open_dump(Path::new(dump))?, &labels)?),
        _ => return Err(usage()),
    };
    // A Wiktionary file says how it was made, so that an older one is built again.
    let format = get("--wiktionary").map(|_| dictionary::FORMAT);
    let mut notes = vec![note, "Senses labelled slang, derogatory, slur, offensive or vulgar are left out.", "word<TAB>part of speech<TAB>uses<TAB>definition"];
    notes.extend(format);
    let text = to_text(credit, &notes, senses);
    fs_err::write(out, &text)?;
    println!("{} senses -> {}", text.lines().filter(|l| !l.starts_with('#')).count(), out.display());
    Ok(())
}
