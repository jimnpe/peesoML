//! `converse-bench`: loads a trained conversational engine read-only and measures it on held-out frames: time per
//! sentence (set `RAYON_NUM_THREADS=2` for the 2-core budget), memory added by loading and
//! running it, and sample sentences beside the reference.
//!
//!   converse-bench --model MODEL_DIR --data DATA_DIR [--n 200] [--beam 3] [--samples 50] [--out samples.md]

use std::fs::{self, File};
use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::time::Instant;

use peeso_converse::Pair;
use peeso_converse::nn::batch::Example;
use peeso_converse::nn::decode::{Options, decode, names};
use peeso_converse::nn::train::{fits, load};
use peeso_converse::nn::vocab::{detokenise, tokens};
use peeso_converse::surface::parse_articles;

fn kb(field: &str) -> u64 {
    let s = fs::read_to_string("/proc/self/status").unwrap_or_default();
    s.lines().find(|l| l.starts_with(field)).and_then(|l| l.split_whitespace().nth(1)).and_then(|n| n.parse().ok()).unwrap_or(0)
}

fn read(path: &PathBuf) -> Vec<Pair> {
    let Ok(f) = File::open(path) else { return Vec::new() };
    BufReader::new(f).lines().map_while(Result::ok).filter_map(|l| serde_json::from_str(&l).ok()).collect()
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let get = |flag: &str| args.iter().position(|a| a == flag).and_then(|i| args.get(i + 1)).cloned();
    let num = |flag: &str, d: usize| get(flag).and_then(|v| v.parse().ok()).unwrap_or(d);
    let (Some(model), Some(data)) = (get("--model").map(PathBuf::from), get("--data").map(PathBuf::from)) else {
        eprintln!("converse-bench: --model and --data are required");
        std::process::exit(2)
    };
    let (n, beam, samples) = (num("--n", 200), num("--beam", 3), num("--samples", 50));
    let cased = fs::read_to_string(data.join("articles.tsv")).map(|t| parse_articles(&t).1).unwrap_or_default();
    let mut sets: Vec<(&str, Vec<Pair>)> = vec![("rare", read(&data.join("heldout.jsonl"))), ("combo", read(&data.join("heldout_combos.jsonl")))];
    for (_, s) in sets.iter_mut() {
        s.retain(|p| fits(&Example::new(p)));
    }
    let (rss0, anon0) = (kb("VmRSS:"), kb("RssAnon:"));
    let t = Instant::now();
    let l = load(&model)?;
    let (m, v) = (&l.model, &l.vocab);
    let load_ms = t.elapsed().as_secs_f64() * 1000.0;
    let size = fs::metadata(model.join("model.safetensors"))?.len();
    let mut times = Vec::new();
    // Rough signs only (Phase 3 is the real check): the sentence equals the reference, and
    // every name in the frame appears in it.
    let (mut same, mut named, mut total) = (0usize, 0usize, 0usize);
    let mut md = format!("# Conversational engine samples (beam {beam}, held-out frames)\n\n| set | frame | reference | engine |\n|---|---|---|---|\n");
    for (name, set) in &sets {
        let every = (set.len() / n.max(1)).max(1);
        for (k, p) in set.iter().step_by(every).take(n).enumerate() {
            let src = Example::new(p).src;
            let t = Instant::now();
            let out = decode(m, v, &src, &[], Options { beam, ..Default::default() })?;
            times.push(t.elapsed().as_secs_f64() * 1000.0);
            let best = out.first().map(|w| w.join(" ")).unwrap_or_default();
            total += 1;
            same += usize::from(best == tokens(&p.text).join(" "));
            let padded = format!(" {best} ");
            named += usize::from(p.frame.concepts().iter().all(|c| padded.contains(&format!(" {} ", tokens(p.frame.say(c)).join(" ")))));
            if k < samples / sets.len() {
                let said = out.first().map(|w| detokenise(w, &names(&p.frame, &cased, &l.casing))).unwrap_or_default();
                md.push_str(&format!("| {name} | `{}` | {} | {} |\n", src.join(" ").replace('|', "/"), p.text.replace('|', "/"), said.replace('|', "/")));
            }
        }
    }
    times.sort_by(f64::total_cmp);
    let pct = |q: f64| times.get(((times.len() as f64 - 1.0) * q).round() as usize).copied().unwrap_or(0.0);
    println!("model file {:.1} MB, load {load_ms:.0} ms", size as f64 / 1e6);
    println!("sentences {}, beam {beam}, threads {}: median {:.1} ms, p95 {:.1} ms, max {:.1} ms", times.len(), std::env::var("RAYON_NUM_THREADS").unwrap_or_else(|_| "all".into()), pct(0.5), pct(0.95), pct(1.0));
    println!("same as reference {same}/{total}, every frame name said {named}/{total}");
    println!("memory added: rss {} KB (peak rss {} KB), anon {} KB", kb("VmRSS:").saturating_sub(rss0), kb("VmHWM:"), kb("RssAnon:").saturating_sub(anon0));
    if let Some(out) = get("--out") {
        fs::write(out, md)?;
    }
    Ok(())
}
