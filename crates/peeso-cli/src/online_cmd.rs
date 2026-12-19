//! `peeso-cli online …`: reading pages into the quarantine overlay.
//!
//!   online read <url>...            fetch politely, extract, keep facts in online.hdc
//!   online test-pages --dir <dir>   the same over saved pages (no network): facts, time
//!   online save-page <url> <file>   saves one page for the offline test set (tests only)

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use online::extract::{MainText, Trafilatura};
use online::fetch::{Fetcher, HttpFetcher, Page};
use online::read::{PageResult, read_page};
use online::store::Store;
use online::today;
use wonder::encode::memory::ConceptMemory;

pub const USAGE: &str = "  peeso-cli online read <url>... [--online online.hdc] [--concepts conceptnet.hdc]... [--wikidata wikidata.hdc]...\n  peeso-cli online test-pages --dir <saved pages> [--online <overlay>] [--facts <facts.tsv>] [--concepts …] [--wikidata …]\n  peeso-cli online save-page <url> <file.html>";

/// Fuzzy threshold of the matcher (DECISIONS: strict fuzzy ≥ 0.85).
const FUZZY: f32 = 0.85;

struct Opts {
    online: PathBuf,
    images: Vec<PathBuf>,
    dir: Option<PathBuf>,
    facts: Option<PathBuf>,
    rest: Vec<String>,
}

fn parse(args: &[String]) -> Opts {
    let mut o = Opts { online: PathBuf::from("online.hdc"), images: Vec::new(), dir: None, facts: None, rest: Vec::new() };
    let mut i = 0;
    while i < args.len() {
        let v = args.get(i + 1).map(PathBuf::from);
        match (args[i].as_str(), v) {
            ("--online", Some(v)) => o.online = v,
            ("--concepts" | "--wikidata", Some(v)) => o.images.push(v),
            ("--dir", Some(v)) => o.dir = Some(v),
            ("--facts", Some(v)) => o.facts = Some(v),
            _ => {
                o.rest.push(args[i].clone());
                i += 1;
                continue;
            }
        }
        i += 2;
    }
    if o.images.is_empty() {
        o.images.push(PathBuf::from("conceptnet.hdc"));
    }
    o
}

fn memory(o: &Opts) -> io::Result<ConceptMemory> {
    let refs: Vec<&Path> = o.images.iter().map(PathBuf::as_path).collect();
    ConceptMemory::open(&refs, FUZZY)
}

fn keep(store: &mut Store, r: &PageResult) -> usize {
    r.facts.iter().filter_map(|(rec, ..)| store.add(rec.clone())).count()
}

pub fn run(args: &[String]) -> io::Result<()> {
    let o = parse(args);
    let cmd = o.rest.first().map(String::as_str).unwrap_or("");
    match cmd {
        "save-page" => {
            let (Some(url), Some(out)) = (o.rest.get(1), o.rest.get(2)) else { return Err(io::Error::other("save-page <url> <file>")) };
            let page = HttpFetcher::new().fetch(url).map_err(|e| io::Error::other(format!("{url}: {e}")))?;
            fs::write(out, &page.html)?;
            println!("saved {} bytes from {url} -> {out} (test set only)", page.html.len());
        }
        "read" => {
            let (mut mem, ex, mut store, mut http) = (memory(&o)?, Trafilatura::new(), Store::open(&o.online)?, HttpFetcher::new());
            for url in &o.rest[1..] {
                match http.fetch(url) {
                    Ok(page) => {
                        let r = read_page(&page, &ex, &mut mem, &today());
                        drop(page);
                        let added = keep(&mut store, &r);
                        println!("{url}: \"{}\" on {} ({}): {} facts ({added} new), {:.0} ms", r.title, r.site, r.licence, r.facts.len(), r.millis);
                    }
                    Err(e) => println!("{url}: not read: {e}"),
                }
            }
            store.save()?;
        }
        "test-pages" => test_pages(&o)?,
        _ => return Err(io::Error::other(format!("online commands:\n{USAGE}"))),
    }
    Ok(())
}

/// Saved pages: `<dir>/manifest.tsv` lists `file<TAB>url<TAB>fetched` per page.
fn test_pages(o: &Opts) -> io::Result<()> {
    let dir = o.dir.clone().ok_or_else(|| io::Error::other("--dir <saved pages> is needed"))?;
    let manifest = fs::read_to_string(dir.join("manifest.tsv"))?;
    let (mut mem, ex) = (memory(o)?, Trafilatura::new());
    let mut store = Store::open(&o.online)?;
    // Facts only (no page words) in the file; `--show-words` prints the matched words to the
    // terminal for checking, never to a file.
    let show = o.rest.iter().any(|a| a == "--show-words");
    let mut rows = String::from("page\tsite\trule\tfact\n");
    let (mut pages, mut empty, mut facts, mut ms) = (0, 0, 0, 0.0);
    println!("page | extracted chars | sentences | rule hits | facts | ms\n---|---|---|---|---|---");
    for line in manifest.lines().filter(|l| !l.starts_with('#') && !l.trim().is_empty()) {
        let c: Vec<&str> = line.split('\t').collect();
        let (Some(file), Some(url)) = (c.first(), c.get(1)) else { continue };
        let page = Page { url: url.to_string(), html: fs::read(dir.join(file))? };
        let r = read_page(&page, &ex as &dyn MainText, &mut mem, c.get(2).copied().unwrap_or("unknown"));
        pages += 1;
        empty += usize::from(!r.extracted || r.text_chars < 500);
        facts += r.facts.len();
        ms += r.millis;
        println!("{file} | {} | {} | {} | {} | {:.0}", r.text_chars, r.sentences, r.rule_hits, r.facts.len(), r.millis);
        for (rec, rule, x, y) in &r.facts {
            rows.push_str(&format!("{file}\t{}\t{rule}\t{} {} {}\n", rec.site, rec.from, rec.relation.name(), rec.to));
            if show {
                println!("    {} {} {}   <- [{x}] / [{y}] ({rule})", rec.from, rec.relation.name(), rec.to);
            }
        }
        keep(&mut store, &r);
    }
    store.save()?;
    let trusted = store.records.iter().filter(|r| store.trusted(r)).count();
    println!(
        "\n{pages} pages, {empty} with little or no text (< 500 chars), {facts} facts ({:.1} per page), {:.0} ms per page; overlay {} records, {trusted} confirmed by 2+ sites -> {}",
        facts as f64 / pages.max(1) as f64,
        ms / pages.max(1) as f64,
        store.records.len(),
        o.online.display()
    );
    if let Some(path) = &o.facts {
        fs::write(path, rows)?;
    }
    Ok(())
}
