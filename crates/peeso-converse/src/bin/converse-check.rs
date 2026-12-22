//! `converse-check`: runs the whole conversational engine (route, greedy, lazy beam 3, template) on held-out
//! frames and reports how often each path is taken, its time, why sentences were rejected,
//! and the grammar flags; also checks the reference sentences themselves, and lists the
//! grammar flags in the training sentences for the next data pass.
//!
//!   converse-check --model MODEL_DIR --data DATA_DIR [--concepts cn.hdc] [--wordnet dict]
//!     [--n 500] [--budget 50] [--out DIR]   (report.md, samples.md, shown.jsonl, rejections.jsonl)

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};

use peeso_converse::allowed::Allowed;
use peeso_converse::check::Checker;
use peeso_converse::grammar::Grammar;
use peeso_converse::nn::batch::Example;
use peeso_converse::nn::train::{fits, load};
use peeso_converse::phrasing::Variants;
use peeso_converse::required::Rules;
use peeso_converse::speak::Speaker;
use peeso_converse::surface::parse_articles;
use peeso_converse::{Pair, split};
use wonder::encode::memory::ConceptMemory;

fn read(path: &Path) -> Vec<Pair> {
    let Ok(f) = File::open(path) else { return Vec::new() };
    BufReader::new(f).lines().map_while(Result::ok).filter_map(|l| serde_json::from_str(&l).ok()).collect()
}

fn pct(v: &mut [f64], q: f64) -> f64 {
    v.sort_by(f64::total_cmp);
    v.get(((v.len() as f64 - 1.0) * q).round() as usize).copied().unwrap_or(0.0)
}

fn kind(reason: &str) -> String {
    reason.split(':').next().unwrap_or(reason).to_string()
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let get = |flag: &str| args.iter().position(|a| a == flag).and_then(|i| args.get(i + 1)).cloned();
    let (Some(model), Some(data)) = (get("--model").map(PathBuf::from), get("--data").map(PathBuf::from)) else {
        eprintln!("converse-check: --model and --data are required");
        std::process::exit(2)
    };
    let n: usize = get("--n").and_then(|v| v.parse().ok()).unwrap_or(500);
    // Time for one answer in ms; `inf` for none (Phase 3 measured without one).
    let budget_ms: f64 = get("--budget").and_then(|v| v.parse().ok()).unwrap_or(50.0);
    let out = PathBuf::from(get("--out").unwrap_or_else(|| ".".into()));
    fs::create_dir_all(&out)?;
    let (articles, cased) = parse_articles(&fs::read_to_string(data.join("articles.tsv")).unwrap_or_default());
    let grammar = match get("--wordnet") {
        Some(d) => {
            let mut g = Grammar::load(Path::new(&d), articles, cased)?;
            // Kinds as the data decided them (`--names` to judge another model's output by them).
            let table = get("--names").map(PathBuf::from).unwrap_or_else(|| data.join("names.tsv"));
            g.kinds = peeso_converse::names::NameTable::load(&table).ok();
            Some(g)
        }
        None => None,
    };
    let memory = match get("--concepts") {
        Some(p) => Some(ConceptMemory::open(&[Path::new(&p)], 0.85)?),
        None => None,
    };
    let variants = Variants::load(Path::new("data/converse/phrasing.lang"))?;
    let allowed = Allowed::build(&variants, &fs::read_to_string("data/converse/allowed.txt")?)?;
    let spans = get("--spans").map(PathBuf::from).unwrap_or_else(|| model.join("spans.tsv"));
    let spans = Some(peeso_converse::spans::Spans::load(&spans).map_err(|e| format!("{}: {e}", spans.display()))?);
    let checker = Checker { rules: Rules::load(Path::new("data/converse/required.txt"))?, allowed, memory, grammar, content: None, spans };
    let sensitive = split::parse_list(&fs::read_to_string("data/converse/sensitive.txt")?);
    let names = peeso_converse::names::NameTable::load(&data.join("names.tsv")).unwrap_or_default();
    let mut sp = Speaker { loaded: load(&model)?, checker, names, sensitive, beam: 3, budget_ms };
    let mut report = format!("# Conversational engine check (budget {budget_ms} ms per answer)\n\n");
    let mut log = File::create(out.join("rejections.jsonl"))?;
    let mut shown = File::create(out.join("shown.jsonl"))?;
    let mut samples = String::from("| set | path | reference | shown |\n|---|---|---|---|\n");
    for (name, file) in [("rare", "heldout.jsonl"), ("combo", "heldout_combos.jsonl")] {
        let set: Vec<Pair> = read(&data.join(file)).into_iter().filter(|p| fits(&Example::new(p))).collect();
        let every = (set.len() / n.max(1)).max(1);
        let picked: Vec<&Pair> = set.iter().step_by(every).take(n).collect();
        let (mut paths, mut times): (BTreeMap<String, usize>, BTreeMap<String, Vec<f64>>) = (BTreeMap::new(), BTreeMap::new());
        let (mut reasons, mut flags): (BTreeMap<String, usize>, BTreeMap<String, usize>) = (BTreeMap::new(), BTreeMap::new());
        let (mut ref_ok, mut ref_reasons) = (0usize, BTreeMap::new());
        for (i, p) in picked.iter().enumerate() {
            let template = p.template.clone().unwrap_or_else(|| p.text.clone());
            let s = sp.say(&p.frame, &template)?;
            let path = format!("{:?}", s.path).to_lowercase();
            *paths.entry(path.clone()).or_default() += 1;
            times.entry(path.clone()).or_default().push(s.ms);
            for r in &s.rejections {
                for x in &r.reasons {
                    *reasons.entry(kind(x)).or_default() += 1;
                }
                writeln!(log, "{}", serde_json::json!({"set": name, "frame": p.frame, "stage": r.stage, "sentence": r.sentence, "reasons": r.reasons}))?;
            }
            writeln!(shown, "{}", serde_json::json!({"set": name, "path": s.path, "ms": s.ms, "frame": p.frame, "reference": p.text, "template": template, "shown": s.text}))?;
            for f in &s.flags {
                *flags.entry(f.clone()).or_default() += 1;
            }
            if i < 40 {
                samples.push_str(&format!("| {name} | {path} | {} | {} |\n", p.text.replace('|', "/"), s.text.replace('|', "/")));
            }
            let v = sp.checker.check(&p.frame, &p.text);
            if v.ok() {
                ref_ok += 1;
            }
            for x in v.reasons {
                *ref_reasons.entry(x).or_default() += 1;
            }
        }
        // A sentence about another frame must fail (a rough test of how strict the check is).
        let subject = |p: &Pair| p.frame.subject.as_ref().map(|e| e.name.clone());
        let mut wrong_ok = 0;
        for (i, p) in picked.iter().enumerate() {
            let other = (1..picked.len()).map(|k| picked[(i + k) % picked.len()]).find(|o| subject(o) != subject(p));
            if let Some(o) = other.filter(|o| sp.checker.check(&p.frame, &o.text).ok()) {
                wrong_ok += 1;
                writeln!(log, "{}", serde_json::json!({"set": name, "wrong_subject_passed": o.text, "frame": p.frame}))?;
            }
        }
        let total = picked.len().max(1);
        report += &format!("## {name} held-out set: {} frames\n\npath | share | p50 ms | p95 ms | p99 ms\n---|---|---|---|---\n", picked.len());
        for (k, c) in &paths {
            let t = times.get_mut(k).expect("same keys");
            report += &format!("{k} | {:.1}% ({c}) | {:.1} | {:.1} | {:.1}\n", 100.0 * *c as f64 / total as f64, pct(t, 0.5), pct(t, 0.95), pct(t, 0.99));
        }
        let needed_beam = ["beam", "template", "deadline"].iter().map(|k| paths.get(*k).copied().unwrap_or(0)).sum::<usize>();
        let mut all: Vec<f64> = times.values().flatten().copied().collect();
        report += &format!("all | 100% | {:.1} | {:.1} | {:.1}\n", pct(&mut all, 0.5), pct(&mut all, 0.95), pct(&mut all, 0.99));
        report += &format!("\nNeeded beam (greedy failed): {:.1}%\n\nRejection reasons (all candidates):\n\n", 100.0 * needed_beam as f64 / total as f64);
        for (k, c) in &reasons {
            report += &format!("- {k}: {c}\n");
        }
        report += &format!("\nSentences about another subject wrongly passing: {wrong_ok}/{total}.\n");
        report += &format!("\nReference sentences passing the check: {ref_ok}/{total}. Their most common failures:\n\n");
        let mut rr: Vec<(String, usize)> = ref_reasons.into_iter().collect();
        rr.sort_by_key(|x| std::cmp::Reverse(x.1));
        for (k, c) in rr.iter().take(25) {
            report += &format!("- {k}: {c}\n");
        }
        report += "\nGrammar flags on shown sentences:\n\n";
        for (k, c) in &flags {
            report += &format!("- {k}: {c}\n");
        }
        report += "\n";
    }
    // Grammar flags in the training sentences, for the next data pass.
    if sp.checker.grammar.is_some() {
        let mut counts: BTreeMap<String, usize> = BTreeMap::new();
        for p in read(&data.join("train.jsonl")).iter().filter(|p| p.source == "graph") {
            sp.checker.memory = None;
            for f in sp.checker.check(&p.frame, &p.text).flags {
                *counts.entry(f).or_default() += 1;
            }
        }
        let mut v: Vec<(String, usize)> = counts.into_iter().collect();
        v.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        let mut md = format!("# Grammar list for the next data pass\n\nFlags in the generated (graph) training sentences: {} distinct.\n\n| flag | sentences |\n|---|---|\n", v.len());
        for (k, c) in v.iter().take(400) {
            md += &format!("| {k} | {c} |\n");
        }
        fs::write(out.join("grammar-list.md"), md)?;
    }
    fs::write(out.join("report.md"), &report)?;
    fs::write(out.join("samples.md"), samples)?;
    print!("{report}");
    Ok(())
}
