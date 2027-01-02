//! `peeso-cli compile-dictionary`: one dictionary file from Open English WordNet, Princeton
//! WordNet or the English Wiktionary dump.

use std::io;
use std::path::Path;

use dictionary::{list, to_text, wiktionary, wordnet};
use fairness::labels::LabelMap;
use fairness::wiktionary::open_dump;

pub const USAGE: &str = "  peeso-cli compile-dictionary --wordnet <folder> --name \"Open English WordNet 2026 (CC BY 4.0)\" [--princeton <WordNet 3.0 folder>] --out english.dict   (then chat --dictionary english.dict)
  peeso-cli compile-dictionary --wiktionary enwiktionary-latest-pages-articles.xml.bz2 --out wiktionary.dict   (CC BY-SA 4.0; about 1.7 GB to download first)
  peeso-cli compile-dictionary --abbreviation-list <wikitext> --revision <number> --out computing.dict   (Wikipedia's list of computing and IT abbreviations)";

const LIST: &str = "Wikipedia's list of computing and IT abbreviations (CC BY-SA 4.0)";

const WIKTIONARY: &str = "English Wiktionary (CC BY-SA 4.0)";

pub fn run(args: &[String]) -> io::Result<()> {
    let get = |flag: &str| args.iter().position(|a| a == flag).and_then(|i| args.get(i + 1));
    let usage = || io::Error::new(io::ErrorKind::InvalidInput, format!("usage:\n{USAGE}"));
    let out = Path::new(get("--out").ok_or_else(usage)?);
    if let Some(page) = get("--abbreviation-list") {
        let revision = get("--revision").ok_or_else(usage)?;
        let from = format!("From https://en.wikipedia.org/w/index.php?title=List_of_computing_and_IT_abbreviations&oldid={revision} by its contributors, markup and references removed. This file is a derived work under CC BY-SA 4.0.");
        return write(out, &to_text(LIST, &[&from, "word<TAB>part of speech<TAB>uses<TAB>definition"], list::read(&fs_err::read_to_string(page)?)));
    }
    let labels = LabelMap::load(Path::new(get("--labels").map_or("data/fairness/usage-labels.tsv", |l| l)))?;
    let mut adult = Vec::new();
    let (credit, note, senses) = match (get("--wordnet"), get("--wiktionary")) {
        (Some(dir), None) => (get("--name").ok_or_else(usage)?.as_str(), "Definitions quoted from WordNet, examples left out. Derived from Princeton WordNet, whose 3.0 release gives the use counts and usage labels.", wordnet::read(Path::new(dir), Path::new(get("--princeton").unwrap_or(dir)), &labels)?),
        (None, Some(dump)) => (WIKTIONARY, "Definitions by Wiktionary contributors, https://en.wiktionary.org, markup removed. This file is a derived work under CC BY-SA 4.0.", {
            let path = Path::new(get("--subjects").map_or("data/content/adult-subjects.txt", |s| s));
            let lines = |p: &Path| -> io::Result<Vec<String>> { Ok(fs_err::read_to_string(p)?.lines().map(|l| l.trim().to_lowercase()).filter(|l| !l.is_empty() && !l.starts_with('#')).collect()) };
            let subjects = wiktionary::Subjects { labels: lines(path)?.into_iter().collect(), two_sign: lines(&path.with_file_name("adult-two-sign.txt"))? };
            let (senses, marked) = wiktionary::read_marked(open_dump(Path::new(dump))?, &labels, &subjects)?;
            adult = marked.into_iter().map(|(w, d)| format!("{}{w}\t{d}", dictionary::ADULT)).collect();
            senses
        }),
        _ => return Err(usage()),
    };
    // A Wiktionary file says how it was made, so that an older one is built again.
    let format = get("--wiktionary").map(|_| dictionary::FORMAT);
    let mut notes = vec![note, "Senses labelled slang, derogatory, slur, offensive or vulgar are left out.", "word<TAB>part of speech<TAB>uses<TAB>definition"];
    notes.extend(format);
    notes.extend(adult.iter().map(String::as_str));
    write(out, &to_text(credit, &notes, senses))
}

fn write(out: &Path, text: &str) -> io::Result<()> {
    fs_err::write(out, text)?;
    println!("{} senses -> {}", text.lines().filter(|l| !l.starts_with('#')).count(), out.display());
    Ok(())
}
