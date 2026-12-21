//! `mouth-data`: builds the mouth's training pairs (Phase 1) from the decided phrasing sources
//! and writes `train.jsonl`, `heldout.jsonl` and `report.md` into `--out`.
//!
//!   mouth-data --out DIR [--conceptnet-dump assertions.csv.gz] [--concepts cn.hdc]
//!     [--lod lod.hdc]... [--pack it.hdc]... [--seed data/common_sense_seed.toml]
//!     [--simplewiki simplewiki-…-pages-articles.xml.bz2] [--oasst oasst_ready.messages.jsonl.gz]
//!     [--subjects 30000] [--per-frame 3]
//!
//! The dump is read once and cached as DIR/articles.tsv and DIR/surface.tsv.

use std::collections::{BTreeMap, HashMap};
use std::fs::{self, File};
use std::io::{self, BufRead, BufReader, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Instant;

use answer::{Answerer, Config, Sources};
use peeso_mouth::frame::{Entity, Frame, Object, Question, ReplyType, Slang};
use peeso_mouth::phrasing::{Variants, fnv, realise};
use peeso_mouth::surface::{self, Articles, SurfacePair};
use peeso_mouth::{Pair, convo, generate, handwritten, split, wiki, wikitext};

const CN_LICENCE: &str = "CC BY-SA 4.0 (ConceptNet 5.7; some assertions CC BY 4.0)";
const SW_LICENCE: &str = "CC BY-SA 4.0 (Simple English Wikipedia)";
const OA_LICENCE: &str = "Apache-2.0 (OpenAssistant oasst1)";
const HW_LICENCE: &str = "AGPL-3.0 (peesoML, hand-written)";

#[derive(Default)]
struct Opts {
    out: PathBuf,
    dump: Option<PathBuf>,
    sources: Sources,
    simplewiki: Option<PathBuf>,
    oasst: Option<PathBuf>,
    subjects: usize,
    per_frame: usize,
}

fn opts() -> Opts {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut o = Opts { subjects: 30_000, per_frame: 3, ..Default::default() };
    for pair in args.chunks(2) {
        let [flag, v] = pair else { die(&format!("{} needs a value", pair[0])) };
        let p = PathBuf::from(v);
        match flag.as_str() {
            "--out" => o.out = p,
            "--conceptnet-dump" => o.dump = Some(p),
            "--concepts" => o.sources.conceptnet.push(p),
            "--lod" => o.sources.lod.push(p),
            "--pack" => o.sources.packs.push(p),
            "--seed" => o.sources.seed = Some(p),
            "--simplewiki" => o.simplewiki = Some(p),
            "--oasst" => o.oasst = Some(p),
            "--subjects" => o.subjects = v.parse().unwrap_or_else(|_| die("--subjects: not a number")),
            "--per-frame" => o.per_frame = v.parse().unwrap_or_else(|_| die("--per-frame: not a number")),
            other => die(&format!("unknown option {other}")),
        }
    }
    if o.out.as_os_str().is_empty() {
        die("--out is required");
    }
    o
}

fn die(msg: &str) -> ! {
    eprintln!("mouth-data: {msg}");
    std::process::exit(2)
}

fn gz(path: &Path) -> io::Result<Box<dyn BufRead>> {
    Ok(Box::new(BufReader::new(flate2::read::MultiGzDecoder::new(File::open(path)?))))
}

/// Articles and surface pairs, from the cache or one pass over the dump.
fn surface_data(o: &Opts) -> io::Result<(Articles, Vec<SurfacePair>)> {
    let (art, sur) = (o.out.join("articles.tsv"), o.out.join("surface.tsv"));
    if art.exists() && sur.exists() {
        let pairs = fs::read_to_string(&sur)?
            .lines()
            .filter_map(|l| {
                let f: Vec<&str> = l.split('\t').collect();
                let s = |i: usize| f.get(i).map(|x| x.to_string());
                Some(SurfacePair { start: s(0)?, relation: s(1)?, end: s(2)?, sentence: s(3)?, dataset: s(4)?, license: s(5)? })
            })
            .collect();
        return Ok((surface::parse_articles(&fs::read_to_string(&art)?), pairs));
    }
    let Some(dump) = &o.dump else { return Ok((Articles::new(), Vec::new())) };
    let (a, p) = surface::read(gz(dump)?)?;
    fs::write(&art, surface::articles_tsv(&a))?;
    let rows: String = p.iter().map(|p| format!("{}\t{}\t{}\t{}\t{}\t{}\n", p.start, p.relation, p.end, p.sentence, p.dataset, p.license)).collect();
    fs::write(&sur, rows)?;
    Ok((a, p))
}

fn question_for(relation: &str) -> Question {
    match relation {
        "UsedFor" | "CapableOf" => Question::UsedFor,
        "AtLocation" => Question::Where,
        "Causes" => Question::Effects,
        "Antonym" | "DistinctFrom" => Question::Opposite,
        _ => Question::WhatIs,
    }
}

/// Most surface pairs kept per subject, so a few well-described concepts don't dominate.
const SURFACE_PER_SUBJECT: u32 = 4;

fn surface_pairs(pairs: &[SurfacePair]) -> Vec<Pair> {
    let mut per: HashMap<&str, u32> = HashMap::new();
    pairs
        .iter()
        .filter(|s| {
            let n = per.entry(s.start.as_str()).or_default();
            *n += 1;
            *n <= SURFACE_PER_SUBJECT
        })
        .map(|s| {
            let mut f = Frame::social(ReplyType::Answer);
            f.question = question_for(&s.relation);
            f.subject = Some(Entity { name: s.start.clone(), sense: None });
            f.relation = Some(s.relation.clone());
            f.objects = vec![Object { name: s.end.clone(), relation: None, via: None, via_relation: None, label: None }];
            f.credit = vec![format!("ConceptNet 5.7 ({}; {})", s.dataset, s.license)];
            Pair { source: "surface".into(), licence: CN_LICENCE.into(), attribution: Some("ConceptNet 5.7 surface text".into()), frame: f, text: s.sentence.clone(), template: None }
        })
        .collect()
}

/// Concepts to ask about: askable names with at least 5 stored edges, a fixed sample by hash.
fn subjects(a: &Answerer, cn: &Path, n: usize, slang: &[(String, String)]) -> io::Result<Vec<String>> {
    let names = fs::read_to_string(cn.with_extension("hdc.names"))?;
    let g = a.knowledge.graphs.first();
    let mut v: Vec<String> = names.lines().filter_map(|l| l.split('\t').nth(1)).filter(|n| generate::askable(n)).map(str::to_string).collect();
    v.sort_by_key(|n| fnv(n));
    v.dedup();
    let enough = |n: &str| g.is_some_and(|g| g.resolve(n).is_some_and(|id| g.degree(id) >= 5));
    let mut out: Vec<String> = v.into_iter().filter(|n| enough(n)).take(n).collect();
    // The concepts users have their own words for are always asked about.
    for (_, means) in slang {
        if !out.contains(means) && enough(means) {
            out.push(means.clone());
        }
    }
    Ok(out)
}

fn ask(a: &mut Answerer, line: &str) -> Option<(Frame, String)> {
    let r = a.answer(line).ok()?;
    Some((generate::frame(a, &r)?, r.text))
}

fn graph_pairs(o: &Opts, v: &Variants, articles: &Articles, slang: &[(String, String)]) -> io::Result<(Vec<Pair>, usize)> {
    let Some(cn) = o.sources.conceptnet.first() else { return Ok((Vec::new(), 0)) };
    let tmp = o.out.join("scratch-personal.hdc");
    let mut a = Answerer::open_sources(&o.sources, Path::new("data/answer.lang"), &tmp, Config::default())?;
    a.knowledge.inherit = true;
    let subs = subjects(&a, cn, o.subjects, slang)?;
    let mut frames: Vec<(Frame, String)> = Vec::new();
    let mut by_parent: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for x in &subs {
        for q in generate::questions(x) {
            let Some((f, t)) = ask(&mut a, &q) else { continue };
            if f.question == Question::WhatIs && f.relation.as_deref() == Some("IsA") {
                by_parent.entry(f.objects[0].name.clone()).or_default().push(x.clone());
            }
            if f.question == Question::WhatIs && f.relation.as_deref() == Some("HasProperty") {
                let p = f.objects[0].name.clone();
                frames.extend(ask(&mut a, &format!("is {x} {p}?")));
                if let Some((opp, _)) = ask(&mut a, &format!("what is the opposite of {p}?")) {
                    frames.extend(ask(&mut a, &format!("is {x} {}?", opp.objects[0].name)));
                }
            }
            frames.push((f, t));
        }
    }
    for group in by_parent.values() {
        for w in group.chunks(2).filter(|w| w.len() == 2) {
            frames.extend(ask(&mut a, &format!("what do {} and {} have in common?", w[0], w[1])));
        }
    }
    let _ = fs::remove_file(&tmp);
    let mut out = Vec::new();
    for (mut f, template) in frames {
        let subject = f.subject.as_ref().map(|s| s.name.clone()).unwrap_or_default();
        let seed = fnv(&format!("{subject}|{:?}|{:?}", f.question, f.relation));
        // Half the frames that name a concept with a user word say it the user's way.
        if seed.is_multiple_of(2) {
            let names: Vec<String> = f.concepts().iter().map(|c| c.to_string()).collect();
            if let Some((said, means)) = slang.iter().find(|(_, m)| names.contains(m)) {
                f.slang.push(Slang { said: said.clone(), means: means.clone() });
            }
        }
        for text in realise(v, &f, articles, seed, o.per_frame) {
            out.push(Pair { source: "graph".into(), licence: CN_LICENCE.into(), attribution: Some("generated from the base graph".into()), frame: f.clone(), text, template: Some(template.clone()) });
        }
    }
    Ok((out, subs.len()))
}

/// Simple English Wikipedia pairs, read from the dump through `bzcat`.
fn wiki_pairs(path: &Path, stats: &mut BTreeMap<String, u64>) -> io::Result<Vec<Pair>> {
    let mut child = Command::new("bzcat").arg(path).stdout(Stdio::piped()).spawn()?;
    let stdout = child.stdout.take().ok_or_else(|| io::Error::other("bzcat: no stdout"))?;
    let mut out: Vec<Pair> = Vec::new();
    let (mut per_object, mut per_tail): (HashMap<String, u32>, HashMap<String, u32>) = (HashMap::new(), HashMap::new());
    let mut articles = 0u64;
    let pages = wikitext::articles(BufReader::new(stdout), |art| {
        articles += 1;
        for p in wiki::pairs(&art.title, &art.lead) {
            *stats.entry("simplewiki: fully matched sentences".into()).or_default() += 1;
            let obj = p.frame.objects[0].name.to_lowercase();
            let tail = obj.split(' ').rev().take(2).collect::<Vec<_>>().join(" ");
            let (a, b) = (per_object.entry(obj).or_default(), per_tail.entry(tail).or_default());
            *a += 1;
            *b += 1;
            // Stubs like "X is a commune in …" would otherwise flood the set.
            if *a > 20 || *b > 200 {
                continue;
            }
            let url = format!("https://simple.wikipedia.org/wiki/{}", art.title.replace(' ', "_"));
            out.push(Pair { source: "simplewiki".into(), licence: SW_LICENCE.into(), attribution: Some(format!("\"{}\", Simple English Wikipedia, {url}", art.title)), frame: p.frame, text: p.sentence, template: None });
        }
    })?;
    child.wait()?;
    stats.insert("simplewiki: pages in dump".into(), pages);
    stats.insert("simplewiki: articles read".into(), articles);
    Ok(out)
}

fn write_jsonl(path: &Path, pairs: &[Pair]) -> io::Result<()> {
    let mut w = BufWriter::new(File::create(path)?);
    for p in pairs {
        serde_json::to_writer(&mut w, p)?;
        w.write_all(b"\n")?;
    }
    w.flush()
}

fn count_by_source(pairs: &[Pair]) -> BTreeMap<&str, (usize, usize)> {
    let mut m: BTreeMap<&str, (usize, usize)> = BTreeMap::new();
    for p in pairs {
        let e = m.entry(p.source.as_str()).or_default();
        e.0 += 1;
        e.1 += usize::from(p.frame.reply == ReplyType::Answer);
    }
    m
}

fn main() -> io::Result<()> {
    let o = opts();
    fs::create_dir_all(&o.out)?;
    let started = Instant::now();
    let v = Variants::load(Path::new("data/mouth/phrasing.lang"))?;
    let sens = split::parse_list(&fs::read_to_string("data/mouth/sensitive.txt")?);
    let slang: Vec<(String, String)> = fs::read_to_string("data/mouth/slang.tsv")?.lines().filter(|l| !l.starts_with('#')).filter_map(|l| l.split_once('\t')).map(|(a, b)| (a.into(), b.into())).collect();
    let mut stats: BTreeMap<String, u64> = BTreeMap::new();
    let (articles, sp) = surface_data(&o)?;
    stats.insert("articles known".into(), articles.len() as u64);
    let mut pairs = surface_pairs(&sp);
    eprintln!("surface: {} pairs ({:.0?})", pairs.len(), started.elapsed());
    let (g, n) = graph_pairs(&o, &v, &articles, &slang)?;
    stats.insert("graph: subjects asked".into(), n as u64);
    eprintln!("graph: {} pairs ({:.0?})", g.len(), started.elapsed());
    pairs.extend(g);
    if let Some(sw) = &o.simplewiki {
        pairs.extend(wiki_pairs(sw, &mut stats)?);
        eprintln!("simplewiki done ({:.0?})", started.elapsed());
    }
    if let Some(oa) = &o.oasst {
        let (c, s) = convo::read(gz(oa)?)?;
        stats.insert("oasst: messages".into(), s.messages);
        stats.insert("oasst: social prompts".into(), s.social_prompts);
        stats.insert("oasst: replies to them".into(), s.replies_seen);
        pairs.extend(c.into_iter().map(|(frame, text)| Pair { source: "oasst".into(), licence: OA_LICENCE.into(), attribution: Some("OpenAssistant Conversations (oasst1), 2023-04-12 ready export".into()), frame, text, template: None }));
    }
    for (frame, text) in handwritten::load(Path::new("data/mouth/handwritten.tsv"))? {
        pairs.push(Pair { source: "handwritten".into(), licence: HW_LICENCE.into(), attribution: None, frame, text, template: None });
    }
    let before = pairs.len();
    pairs.retain(|p| !split::sensitive(p, &sens));
    stats.insert("dropped: sensitive topic".into(), (before - pairs.len()) as u64);
    let all = count_by_source(&pairs).into_iter().map(|(k, v)| (k.to_string(), v)).collect::<BTreeMap<_, _>>();
    let (train, held, dropped) = split::split(pairs);
    stats.insert("dropped from train: mentions a held-out subject".into(), dropped as u64);
    write_jsonl(&o.out.join("train.jsonl"), &train)?;
    write_jsonl(&o.out.join("heldout.jsonl"), &held)?;
    let (tr, he) = (count_by_source(&train), count_by_source(&held));
    let mut r = String::from("# Mouth training pairs\n\nsource | pairs before split | train | held-out\n---|---|---|---\n");
    for (k, (n, _)) in &all {
        r += &format!("{k} | {n} | {} | {}\n", tr.get(k.as_str()).map_or(0, |x| x.0), he.get(k.as_str()).map_or(0, |x| x.0));
    }
    r += &format!("**total** | {} | {} | {}\n\n", all.values().map(|x| x.0).sum::<usize>(), train.len(), held.len());
    for (k, n) in &stats {
        r += &format!("- {k}: {n}\n");
    }
    r += &format!("- held-out subjects: {}\n- build time: {:.1?}\n", held.iter().map(split::subject_key).collect::<std::collections::HashSet<_>>().len(), started.elapsed());
    fs::write(o.out.join("report.md"), &r)?;
    print!("{r}");
    Ok(())
}
