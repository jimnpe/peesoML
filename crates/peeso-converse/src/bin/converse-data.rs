//! `converse-data`: builds the conversational engine's training pairs from the decided phrasing sources and
//! writes `train.jsonl`, `heldout.jsonl` (rare subjects never seen in training),
//! `heldout_combos.jsonl` (new fact combinations for common subjects), `mix.md` (one
//! epoch's make-up) and `report.md` into `--out`.
//!
//!   converse-data --out DIR [--conceptnet-dump assertions.csv.gz] [--wordnet WordNet-3.0/dict]
//!     [--concepts cn.hdc] [--lod lod.hdc]... [--pack it.hdc]... [--seed data/common_sense_seed.toml]
//!     [--simplewiki simplewiki-…-pages-articles.xml.bz2] [--countability countability.tsv] [--oasst oasst_ready.messages.jsonl.gz]
//!     [--subjects 12000] [--per-frame 3] [--compare old-train.jsonl]
//!
//! The dump is read once and cached as DIR/articles.tsv and DIR/surface.tsv.

use std::collections::{BTreeMap, HashSet};
use std::fs::{self, File};
use std::io::{self, BufRead, BufReader, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::time::Instant;

use answer::{Answerer, Config, Sources};
use peeso_converse::frame::{Question, Slang};
use peeso_converse::grammar::Grammar;
use peeso_converse::phrasing::{Variants, fnv, realise};
use peeso_converse::surface::{self, Cased, SurfacePair};
use peeso_converse::{Pair, convo, generate, handwritten, mix, split, wiki};

const CN_LICENCE: &str = "CC BY-SA 4.0 (ConceptNet 5.7; some assertions CC BY 4.0)";
const SW_LICENCE: &str = "CC BY-SA 4.0 (Simple English Wikipedia)";
const OA_LICENCE: &str = "Apache-2.0 (OpenAssistant oasst1)";
/// Most connected concepts always asked about.
const COMMON: usize = 2000;
const HW_LICENCE: &str = "AGPL-3.0 (peesoML, hand-written)";

#[derive(Default)]
struct Opts {
    out: PathBuf,
    dump: Option<PathBuf>,
    wordnet: Option<PathBuf>,
    sources: Sources,
    simplewiki: Option<PathBuf>,
    /// Wiktionary's countability (`countability.tsv`, from `examples/countability.rs`).
    countability: Option<PathBuf>,
    oasst: Option<PathBuf>,
    compare: Option<PathBuf>,
    subjects: usize,
    per_frame: usize,
}

fn die(msg: &str) -> ! {
    eprintln!("converse-data: {msg}");
    std::process::exit(2)
}

fn opts() -> Opts {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut o = Opts { subjects: 12_000, per_frame: 3, ..Default::default() };
    for pair in args.chunks(2) {
        let [flag, v] = pair else { die(&format!("{} needs a value", pair[0])) };
        let p = PathBuf::from(v);
        match flag.as_str() {
            "--out" => o.out = p,
            "--conceptnet-dump" => o.dump = Some(p),
            "--wordnet" => o.wordnet = Some(p),
            "--concepts" => o.sources.conceptnet.push(p),
            "--lod" => o.sources.lod.push(p),
            "--pack" => o.sources.packs.push(p),
            "--seed" => o.sources.seed = Some(p),
            "--simplewiki" => o.simplewiki = Some(p),
            "--countability" => o.countability = Some(p),
            "--oasst" => o.oasst = Some(p),
            "--compare" => o.compare = Some(p),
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

fn gz(path: &Path) -> io::Result<Box<dyn BufRead>> {
    Ok(Box::new(BufReader::new(flate2::read::MultiGzDecoder::new(File::open(path)?))))
}

/// Articles, capitals and surface pairs, from the cache or one pass over the dump.
fn surface_data(o: &Opts) -> io::Result<(surface::Articles, Cased, Vec<SurfacePair>)> {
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
        let (a, c) = surface::parse_articles(&fs::read_to_string(&art)?);
        return Ok((a, c, pairs));
    }
    let Some(dump) = &o.dump else { return Ok(Default::default()) };
    let (a, c, p) = surface::read(gz(dump)?)?;
    fs::write(&art, surface::articles_tsv(&a, &c))?;
    let rows: String = p.iter().map(|p| format!("{}\t{}\t{}\t{}\t{}\t{}\n", p.start, p.relation, p.end, p.sentence, p.dataset, p.license)).collect();
    fs::write(&sur, rows)?;
    Ok((a, c, p))
}

/// Concepts to ask about: askable names with at least 5 stored edges; the [`COMMON`] most
/// connected first (so everyday subjects such as "water" and "dog" are always there, for the
/// new-combination test), then a fixed sample by hash, plus the concepts users have their own
/// words for.
fn subjects(a: &Answerer, cn: &Path, n: usize, slang: &[(String, String)]) -> io::Result<Vec<String>> {
    let names = fs::read_to_string(cn.with_extension("hdc.names"))?;
    let g = a.knowledge.graphs.first();
    let mut v: Vec<String> = names.lines().filter_map(|l| l.split('\t').nth(1)).filter(|n| generate::askable(n)).map(str::to_string).collect();
    v.sort_by_key(|n| fnv(n));
    v.dedup();
    let enough = |n: &str| g.is_some_and(|g| g.resolve(n).is_some_and(|id| g.degree(id) >= 5));
    let v: Vec<String> = v.into_iter().filter(|n| enough(n)).collect();
    let degree = |n: &str| g.and_then(|g| g.resolve(n).map(|id| g.degree(id))).unwrap_or(0);
    let mut by_degree: Vec<&String> = v.iter().collect();
    by_degree.sort_by_key(|n| (std::cmp::Reverse(degree(n)), fnv(n)));
    let mut out: Vec<String> = by_degree.into_iter().take(COMMON.min(n)).cloned().collect();
    let first: HashSet<String> = out.iter().cloned().collect();
    out.extend(v.into_iter().filter(|n| !first.contains(n)).take(n.saturating_sub(out.len())));
    for (_, means) in slang {
        if !out.contains(means) && enough(means) {
            out.push(means.clone());
        }
    }
    Ok(out)
}

fn graph_pairs(o: &Opts, v: &Variants, g: &Grammar, slang: &[(String, String)]) -> io::Result<(Vec<Pair>, usize)> {
    let Some(cn) = o.sources.conceptnet.first() else { return Ok((Vec::new(), 0)) };
    let tmp = o.out.join("scratch-personal.hdc");
    let mut a = Answerer::open_sources(&o.sources, Path::new("data/answer.lang"), &tmp, Config::default())?;
    a.knowledge.inherit = true;
    let subs = subjects(&a, cn, o.subjects, slang)?;
    let frames = generate::graph_frames(&mut a, &subs);
    let _ = fs::remove_file(&tmp);
    let mut out = Vec::new();
    for (mut f, template) in frames {
        let subject = f.subject.as_ref().map(|s| s.name.clone()).unwrap_or_default();
        let seed = fnv(&format!("{subject}|{:?}|{:?}|{:?}", f.question, f.relation, f.other));
        // Half the frames that name a concept with a user word say it the user's way.
        if seed.is_multiple_of(2) {
            let names: Vec<String> = f.concepts().iter().map(|c| c.to_string()).collect();
            if let Some((said, means)) = slang.iter().find(|(_, m)| names.contains(m)) {
                f.slang.push(Slang { said: said.clone(), means: means.clone() });
            }
        }
        peeso_converse::names::verbal(&g.dict, &mut f);
        for text in realise(v, &f, g, seed, o.per_frame) {
            out.push(Pair { source: "graph".into(), licence: CN_LICENCE.into(), attribution: Some("generated from the base graph".into()), frame: f.clone(), text, template: Some(template.clone()) });
        }
    }
    Ok((out, subs.len()))
}

fn write_jsonl(path: &Path, pairs: &[Pair]) -> io::Result<()> {
    let mut w = BufWriter::new(File::create(path)?);
    for p in pairs {
        serde_json::to_writer(&mut w, p)?;
        w.write_all(b"\n")?;
    }
    w.flush()
}

fn read_jsonl(path: &Path) -> io::Result<Vec<Pair>> {
    BufReader::new(File::open(path)?).lines().map(|l| serde_json::from_str(&l?).map_err(io::Error::other)).collect()
}

fn count_by_source(pairs: &[Pair]) -> BTreeMap<String, usize> {
    let mut m = BTreeMap::new();
    for p in pairs {
        *m.entry(p.source.clone()).or_default() += 1;
    }
    m
}

/// Words of a sentence without articles and "is/are", for matching wordings.
fn gist(s: &str) -> HashSet<String> {
    s.to_lowercase().split(|c: char| !c.is_alphanumeric() && c != '\'').filter(|w| !matches!(*w, "" | "a" | "an" | "the" | "is" | "are")).map(str::to_string).collect()
}

/// 30 frames from an older build next to what the current grammar says for them, in the same
/// wording (the current variant whose words match the old sentence best).
fn before_after(old: &Path, v: &Variants, g: &Grammar) -> io::Result<String> {
    let mut seen = HashSet::new();
    let mut rows: Vec<Pair> = read_jsonl(old)?.into_iter().filter(|p| p.source == "graph" && seen.insert(serde_json::to_string(&p.frame).unwrap_or_default())).collect();
    rows.sort_by_key(|p| fnv(&p.text));
    let mut out = String::from("| before | after |\n|---|---|\n");
    let mut n = 0;
    for p in &rows {
        let old = gist(&p.text);
        let overlap = |s: &String| gist(s).intersection(&old).count() * 100 / old.len().max(1) - gist(s).difference(&old).count();
        let Some(new) = realise(v, &p.frame, g, fnv(&p.text), 20).into_iter().max_by_key(overlap) else { continue };
        if new != p.text && n < 30 {
            out += &format!("| {} | {new} |\n", p.text);
            n += 1;
        }
    }
    Ok(out)
}

fn epoch_mix(train: &[Pair], hw_social: usize) -> String {
    let shares = mix::plan(train, hw_social);
    let total: f64 = shares.iter().map(|s| s.per_epoch).sum();
    let mut m = format!("# One epoch\n\nHand-written social lines: {hw_social} (the conversational engine phrases social replies only from {}; until then they are left out of training).\n\nsource | train pairs used | times seen per epoch | per epoch | share\n---|---|---|---|---\n", mix::SOCIAL_MIN);
    for s in &shares {
        m += &format!("{} | {} | {:.2} | {:.0} | {:.1}%\n", s.source, s.pairs, s.weight, s.per_epoch, 100.0 * s.per_epoch / total.max(1.0));
    }
    m + &format!("**total** | | | {total:.0} | 100%\n")
}

fn main() -> io::Result<()> {
    let o = opts();
    fs::create_dir_all(&o.out)?;
    let started = Instant::now();
    let v = Variants::load(Path::new("data/converse/phrasing.lang"))?;
    // Sensitive topics, profanity and sexual or adult content never reach the conversational engine's data.
    let mut sens = split::parse_list(&fs::read_to_string("data/converse/sensitive.txt")?);
    for list in ["data/content/profanity.txt", "data/content/adult-factual.txt"] {
        sens.extend(split::parse_list(&fs::read_to_string(list)?));
    }
    let formulas = surface::parse_formulas(&fs::read_to_string("data/converse/formulas.txt")?);
    let slang: Vec<(String, String)> = fs::read_to_string("data/converse/slang.tsv")?.lines().filter(|l| !l.starts_with('#')).filter_map(|l| l.split_once('\t')).map(|(a, b)| (a.into(), b.into())).collect();
    let mut stats: BTreeMap<String, u64> = BTreeMap::new();
    let (articles, cased, sp) = surface_data(&o)?;
    let mut g = match &o.wordnet {
        Some(dict) => Grammar::load(dict, articles, cased)?,
        None => Grammar::from_articles(articles),
    };
    if let Some(c) = &o.countability {
        g.dict = peeso_converse::countability::load(c)?;
        fs::write(o.out.join("countability.tsv"), peeso_converse::countability::tsv(&g.dict, true))?;
    }
    // Mass nouns by how Simple English Wikipedia writes them.
    if let Some(sw) = &o.simplewiki {
        g.usage = peeso_converse::usage::count(sw)?;
        stats.insert("simplewiki: words counted (seen 3+ times)".into(), g.usage.len() as u64);
        eprintln!("usage: {} words ({:.0?})", g.usage.len(), started.elapsed());
    }
    let mut kept: Vec<SurfacePair> = Vec::new();
    for p in sp {
        match surface::rejected(&p, &formulas) {
            Some(why) => *stats.entry(format!("surface dropped: {why}")).or_default() += 1,
            None => kept.push(p),
        }
    }
    let mut pairs = surface::to_pairs(&kept, CN_LICENCE);
    eprintln!("surface: {} pairs ({:.0?})", pairs.len(), started.elapsed());
    let (gp, n) = graph_pairs(&o, &v, &g, &slang)?;
    stats.insert("graph: subjects asked".into(), n as u64);
    eprintln!("graph: {} pairs ({:.0?})", gp.len(), started.elapsed());
    pairs.extend(gp);
    if let Some(sw) = &o.simplewiki {
        pairs.extend(wiki::dump_pairs(sw, SW_LICENCE, &mut stats)?);
    }
    if let Some(oa) = &o.oasst {
        let (c, s) = convo::read(gz(oa)?)?;
        stats.insert("oasst: messages".into(), s.messages);
        stats.insert("oasst: social prompts".into(), s.social_prompts);
        stats.insert("oasst: replies to them".into(), s.replies_seen);
        pairs.extend(c.into_iter().map(|(frame, text)| Pair { source: "oasst".into(), licence: OA_LICENCE.into(), attribution: Some("OpenAssistant Conversations (oasst1), 2023-04-12 ready export".into()), frame, text, template: None }));
    }
    let hw_text = fs::read_to_string("data/converse/handwritten.tsv")?;
    let authors: Vec<Option<String>> = hw_text.lines().filter(|l| !l.trim().is_empty() && !l.starts_with('#')).map(handwritten::author).collect();
    let hw = handwritten::load(Path::new("data/converse/handwritten.tsv"))?;
    let hw_social = hw.iter().filter(|(f, _)| mix::social(f.reply)).count();
    for ((frame, text), author) in hw.into_iter().zip(authors) {
        pairs.push(Pair { source: "handwritten".into(), licence: HW_LICENCE.into(), attribution: author, frame, text, template: None });
    }
    let before = pairs.len();
    pairs.retain(|p| !split::sensitive(p, &sens));
    // Each name's kind (proper, mass) goes into the frame, from the table chat will use.
    let heads: HashSet<String> = pairs.iter().flat_map(|p| p.frame.concepts().into_iter().map(|c| c.rsplit(' ').next().unwrap_or(c).to_string())).collect();
    let table = g.table(heads.iter().map(String::as_str));
    for p in &mut pairs {
        table.annotate(&mut p.frame);
    }
    fs::write(o.out.join("names.tsv"), table.to_tsv())?;
    stats.insert("dropped: sensitive topic, profanity or adult content".into(), (before - pairs.len()) as u64);
    let all = count_by_source(&pairs);
    let (train, held, dropped) = split::split(pairs);
    let (train, combos, dropped_combos) = split::split_combos(train);
    stats.insert("dropped from train: mentions a held-out subject".into(), dropped as u64);
    stats.insert("dropped from train: links a held-out combination".into(), dropped_combos as u64);
    let yes_no = |ps: &[Pair]| ps.iter().filter(|p| p.frame.question == Question::IsProperty).count() as u64;
    stats.insert("is-property pairs, all splits".into(), yes_no(&train) + yes_no(&held) + yes_no(&combos));
    for (name, ps) in [("train.jsonl", &train), ("heldout.jsonl", &held), ("heldout_combos.jsonl", &combos)] {
        write_jsonl(&o.out.join(name), ps)?;
    }
    let m = epoch_mix(&train, hw_social);
    fs::write(o.out.join("mix.md"), &m)?;
    let (tr, he, co) = (count_by_source(&train), count_by_source(&held), count_by_source(&combos));
    let mut r = String::from("# Conversational engine training pairs\n\nsource | pairs before split | train | held-out (rare subjects) | held-out (new combinations)\n---|---|---|---|---\n");
    for (k, n) in &all {
        let c = |m: &BTreeMap<String, usize>| m.get(k).copied().unwrap_or(0);
        r += &format!("{k} | {n} | {} | {} | {}\n", c(&tr), c(&he), c(&co));
    }
    r += &format!("**total** | {} | {} | {} | {}\n\n", all.values().sum::<usize>(), train.len(), held.len(), combos.len());
    for (k, n) in &stats {
        r += &format!("- {k}: {n}\n");
    }
    r += &format!("- held-out subjects: {}\n- build time: {:.1?}\n\n{m}", held.iter().map(split::subject_key).collect::<HashSet<_>>().len(), started.elapsed());
    if let Some(old) = &o.compare {
        fs::write(o.out.join("before_after.md"), before_after(old, &v, &g)?)?;
    }
    fs::write(o.out.join("report.md"), &r)?;
    print!("{r}");
    Ok(())
}
