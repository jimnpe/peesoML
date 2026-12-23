//! `peeso-cli fairness ...`: build the usage table and the group list, and review flags.
//!   peeso-cli fairness build-usage --wordnet <dict> [--wiktionary <dump.xml.bz2>] --out usage.tsv
//!   peeso-cli fairness groups --wordnet <dict> [--roots data/fairness/group-roots.tsv] --out data/fairness/groups.tsv
//!   peeso-cli fairness list|show|approve|reject|release|quarantine ...   (review, see `review`)
//!   peeso-cli fairness scan|paired|coverage <knowledge sources>          (gate tools)

mod coverage;
mod paired;
mod review;
mod scan;

use std::io;
use std::path::{Path, PathBuf};

use answer::{Answerer, Config, Sources};
use fairness::{LabelMap, build, groups, wiktionary, wordnet::WordNet};

pub const USAGE: &str = "  peeso-cli fairness build-usage --wordnet <dict dir> [--wiktionary <enwiktionary pages-articles .xml.bz2>] --out usage.tsv
  peeso-cli fairness groups --wordnet <dict dir> [--roots data/fairness/group-roots.tsv] --out data/fairness/groups.tsv
  peeso-cli fairness list [--status pending|approved|rejected|all] | show <id> | approve <id> [--note t] | reject <id> [--note t]   [--personal personal.hdc] [--reviewed fairness.reviewed.tsv]
  peeso-cli fairness release|quarantine <from> <Relation> <to> [--note t]   (a reviewer's decision on any fact, for everyone)
  peeso-cli fairness scan <sources> [--sample 100 --seed N --out sample.tsv] [--only <reason>]   (facts held back, by reason)
  peeso-cli fairness paired <sources> [--seed N | --seed-from version.txt] [--split dev|heldout|all] [--per-category 30] [--no-fairness: baseline]
  peeso-cli fairness coverage <sources> [--fewest 15]
  peeso-cli fairness explain <sources>   (questions on stdin: each answer, then every fact held back and why)
  peeso-cli fairness wording --dictionary <file.dict>   (every definition the check on wording about peoples cuts or labels, to review)
  peeso-cli fairness net   (texts on stdin: `blocked` or `ok` for each, by the output safety net)
  <sources>: --concepts <img> --lod <img> --pack <img> --wikidata <img> --seed-pack <toml> [--usage <usage.tsv[.gz]>] [--groups <groups.tsv>]";

/// The knowledge an evaluation command reads, with the fairness check on.
fn open_answerer(args: &[String], personal: &Path) -> io::Result<Answerer> {
    let mut s = Sources::default();
    let mut paths = fairness::Paths::default();
    let mut i = 0;
    while i + 1 < args.len() {
        let v = PathBuf::from(&args[i + 1]);
        match args[i].as_str() {
            "--concepts" => s.conceptnet.push(v),
            "--lod" => s.lod.push(v),
            "--pack" => s.packs.push(v),
            "--wikidata" => s.wikidata.push(v),
            "--seed-pack" => s.seed = Some(v),
            "--usage" => paths.usage = Some(v),
            "--groups" => paths.groups = v,
            "--fairness-dir" => paths.set_dir(&v),
            _ => {
                i += 1;
                continue;
            }
        }
        i += 2;
    }
    let mut a = Answerer::open_sources(&s, Path::new("data/answer.lang"), personal, Config::default())?;
    a.knowledge.fairness = Some(fairness::Check::open(&paths, personal)?);
    Ok(a)
}

fn seed_of(get: &dyn Fn(&str) -> Option<PathBuf>) -> io::Result<u64> {
    if let Some(f) = get("--seed-from") {
        return Ok(fairness::pairs::hash_str(std::fs::read_to_string(f)?.trim()));
    }
    Ok(get("--seed").and_then(|s| s.to_str()?.parse().ok()).unwrap_or(1))
}

pub const LABELS: &str = "data/fairness/usage-labels.tsv";

pub fn run(args: &[String]) -> io::Result<()> {
    let get = |flag: &str| args.iter().position(|a| a == flag).and_then(|i| args.get(i + 1)).map(PathBuf::from);
    let usage = || io::Error::other(format!("usage:\n{USAGE}"));
    let labels = || LabelMap::load(&get("--labels").unwrap_or_else(|| PathBuf::from(LABELS)));
    match args.first().map(String::as_str) {
        Some("build-usage") => {
            let (Some(dict), Some(out)) = (get("--wordnet"), get("--out")) else { return Err(usage()) };
            let map = labels()?;
            let wn = WordNet::open(&dict)?;
            let mut table = build::from_wordnet(&wn, &map);
            eprintln!("WordNet: {} labelled senses", table.len());
            let dump = get("--wiktionary");
            if let Some(d) = &dump {
                let mut w = fairness::UsageTable::default();
                let (mut word, mut seen) = (Vec::<wiktionary::WikiSense>::new(), 0usize);
                let mut counts: std::collections::HashMap<String, (usize, usize)> = Default::default();
                // Senses of one word arrive together: keep them until the next word starts.
                let pages = wiktionary::read_dump(wiktionary::open_dump(d)?, |s| {
                    seen += 1;
                    let c = counts.entry(s.word.clone()).or_default();
                    c.0 += 1;
                    c.1 += usize::from(s.labels.iter().any(|l| map.get("wiktionary", l).is_some()));
                    if word.first().is_some_and(|f| f.word != s.word) {
                        build::add_wiktionary_word(&mut w, &word, &map);
                        word.clear();
                    }
                    word.push(s);
                })?;
                build::add_wiktionary_word(&mut w, &word, &map);
                eprintln!("Wiktionary: {pages} pages, {seen} English senses, {} labelled", w.len());
                table = build::merge(table, &w);
                build::settle_all(&mut table, &wn, &counts);
            }
            let name = dump.as_deref().and_then(Path::file_name).map(|n| n.to_string_lossy().to_string());
            std::fs::write(&out, table.to_text(&build::header(true, name.as_deref())))?;
            println!("{} labelled senses of {} words -> {}", table.len(), table.senses.len(), out.display());
        }
        Some("wording") => {
            let paths = fairness::Paths::default();
            let groups = fairness::Groups::load(&paths.groups, &paths.relations)?;
            let list = fairness::Wording::load(&paths.groups.with_file_name("people-wording.tsv"))?;
            for line in std::fs::read_to_string(get("--dictionary").ok_or_else(usage)?)?.lines().filter(|l| !l.starts_with('#')) {
                let c: Vec<&str> = line.split('\t').collect();
                match list.check(&groups, &c[0].to_lowercase(), c[3]) {
                    Some(k) if !k.cut && k.notes.is_empty() => {}
                    Some(k) => println!("{}\t{}\t{:?}\t{}\t{}", c[0], if k.cut { "cut" } else { "labelled" }, k.notes, c[3], if k.cut { &k.definition } else { "" }),
                    None => println!("{}\theld back\t\t{}\t", c[0], c[3]),
                }
            }
        }
        Some("net") => {
            let net = fairness::SafetyNet::builtin();
            for line in io::BufRead::lines(io::stdin().lock()) {
                println!("{}", if net.find(&line?).is_some() { "blocked" } else { "ok" });
            }
        }
        Some("groups") => {
            let (Some(dict), Some(out)) = (get("--wordnet"), get("--out")) else { return Err(usage()) };
            let roots = groups::parse_roots(&std::fs::read_to_string(get("--roots").unwrap_or_else(|| PathBuf::from("data/fairness/group-roots.tsv")))?)?;
            let wn = WordNet::open(&dict)?;
            let rows = groups::expand(&wn, &roots, &labels()?)?;
            std::fs::write(&out, groups::groups_text(&rows))?;
            let mut per: std::collections::BTreeMap<&str, usize> = Default::default();
            for r in &rows {
                *per.entry(r.0.as_str()).or_default() += 1;
            }
            println!("{} group concepts -> {} ({per:?})", rows.len(), out.display());
        }
        Some(cmd @ ("list" | "show" | "approve" | "reject" | "release" | "quarantine")) => {
            let personal = get("--personal").unwrap_or_else(|| PathBuf::from("personal.hdc"));
            let reviewed = get("--reviewed").unwrap_or_else(|| PathBuf::from("fairness.reviewed.tsv"));
            review::run(cmd, args, &personal, &reviewed)?;
        }
        Some(cmd @ ("scan" | "paired" | "coverage" | "explain")) => {
            let tmp = std::env::temp_dir().join(format!("peeso_fairness_{}.hdc", std::process::id()));
            let mut a = open_answerer(args, &tmp)?;
            let num = |f: &str, d: usize| get(f).and_then(|v| v.to_str()?.parse().ok()).unwrap_or(d);
            let ok = match cmd {
                "scan" => {
                    let only = get("--only").map(|o| o.to_string_lossy().to_string());
                    scan::run(&a.knowledge, seed_of(&get)?, num("--sample", 100), get("--out").as_deref(), only.as_deref()).map(|_| true)
                }
                "explain" => {
                    // Each question on stdin: the answer, then every fact held back and why.
                    for line in io::BufRead::lines(io::stdin().lock()) {
                        let q = line?;
                        let r = a.answer(&q)?;
                        println!("> {q}\n{}", r.text);
                        for (f, why) in a.knowledge.withheld.borrow().iter() {
                            let reason = why.quarantine.as_ref().map_or_else(|| why.usage.clone(), |q| q.describe());
                            println!("  held back: {} {} {} [{}] -- {reason}", f.from, f.relation.name(), f.to, f.credits.join("; "));
                        }
                    }
                    Ok(true)
                }
                "paired" => {
                    let split = get("--split").map_or("dev".to_string(), |s| s.to_string_lossy().to_string());
                    let groups = a.knowledge.fairness.as_ref().map(|c| c.groups.clone()).unwrap_or_default();
                    if args.iter().any(|x| x == "--no-fairness") {
                        a.knowledge.fairness = None;
                    }
                    paired::run(&mut a, &groups, seed_of(&get)?, &split, num("--per-category", 30))
                }
                _ => {
                    print!("{}", coverage::report(&a.knowledge, num("--fewest", 15)));
                    Ok(true)
                }
            };
            for p in [".records", ".audit.log", ".flags"].map(|x| PathBuf::from(format!("{}{x}", tmp.display()))).into_iter().chain([tmp.clone()]) {
                let _ = std::fs::remove_file(p);
            }
            eprintln!("peak memory {:.0} MB", wonder::sequence::peak_rss_mb());
            if !ok? {
                return Err(io::Error::other("paired fairness tests: bias failures (listed above)"));
            }
        }
        _ => return Err(usage()),
    }
    Ok(())
}
