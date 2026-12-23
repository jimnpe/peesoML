//! `converse-train`: trains the conversational engine on `converse-data`'s output, CPU only.
//!
//!   converse-train --data DIR --out MODEL_DIR [--epochs 1] [--batch 64] [--lr 0.002] [--decay 0.5]
//!     [--vocab 10000] [--min-count 3] [--max-steps 0] [--resume STEP] [--eval 2000] [--samples 25]
//!
//! Each epoch is drawn with `mix::epoch` (ConceptNet sentences capped, Wikipedia and
//! hand-written pairs up-weighted, social frames left out until there are enough hand-written
//! lines). Writes MODEL_DIR/{model.safetensors,config.json,vocab.json,train.log,samples.md}.

use std::fs::{self, File};
use std::io::{self, BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::time::Instant;

use peeso_converse::nn::batch::Example;
use peeso_converse::nn::decode::{Options, decode, names};
use peeso_converse::nn::model::{Config, parameters};
use peeso_converse::nn::train::{Trainer, buckets, fits, loss, save, save_casing};
use peeso_converse::nn::vocab::{Vocab, casing, detokenise};
use peeso_converse::{Pair, mix};

struct Opts {
    data: PathBuf,
    out: PathBuf,
    epochs: usize,
    batch: usize,
    lr: f64,
    /// Learning rate factor per epoch after the first (never below 1/8 of the start).
    decay: f64,
    vocab: usize,
    min_count: u32,
    max_steps: usize,
    /// Go on from the checkpoint in `--out` saved at this step (the batch order is fixed by seed).
    resume: usize,
    eval: usize,
    samples: usize,
}

fn die(msg: &str) -> ! {
    eprintln!("converse-train: {msg}");
    std::process::exit(2)
}

fn opts() -> Opts {
    let mut o = Opts { data: PathBuf::new(), out: PathBuf::new(), epochs: 1, batch: 64, lr: 0.002, decay: 0.5, vocab: 10_000, min_count: 3, max_steps: 0, resume: 0, eval: 2000, samples: 25 };
    let args: Vec<String> = std::env::args().skip(1).collect();
    for pair in args.chunks(2) {
        let [flag, v] = pair else { die(&format!("{} needs a value", pair[0])) };
        let n = || v.parse::<usize>().unwrap_or_else(|_| die(&format!("{flag}: not a number")));
        match flag.as_str() {
            "--data" => o.data = v.into(),
            "--out" => o.out = v.into(),
            "--epochs" => o.epochs = n(),
            "--batch" => o.batch = n(),
            "--lr" => o.lr = v.parse().unwrap_or_else(|_| die("--lr: not a number")),
            "--decay" => o.decay = v.parse().unwrap_or_else(|_| die("--decay: not a number")),
            "--vocab" => o.vocab = n(),
            "--min-count" => o.min_count = n() as u32,
            "--max-steps" => o.max_steps = n(),
            "--resume" => o.resume = n(),
            "--eval" => o.eval = n(),
            "--samples" => o.samples = n(),
            _ => die(&format!("unknown flag {flag}")),
        }
    }
    if o.data.as_os_str().is_empty() || o.out.as_os_str().is_empty() {
        die("--data and --out are required");
    }
    o
}

fn read(path: &Path) -> io::Result<Vec<Pair>> {
    let mut out = Vec::new();
    for line in BufReader::new(File::open(path)?).lines() {
        out.push(serde_json::from_str(&line?).map_err(io::Error::other)?);
    }
    Ok(out)
}

/// An even spread of up to `n` examples that fit.
fn spread(ex: &[Example], n: usize) -> Vec<&Example> {
    let fit: Vec<&Example> = ex.iter().filter(|e| fits(e)).collect();
    let step = (fit.len() / n.max(1)).max(1);
    fit.into_iter().step_by(step).take(n).collect()
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let o = opts();
    fs::create_dir_all(&o.out)?;
    let mut log = File::create(o.out.join("train.log"))?;
    let mut say = |s: String| {
        eprintln!("{s}");
        let _ = writeln!(log, "{s}");
    };
    let t0 = Instant::now();
    let train = read(&o.data.join("train.jsonl"))?;
    let held = read(&o.data.join("heldout.jsonl"))?;
    let combos = read(&o.data.join("heldout_combos.jsonl")).unwrap_or_default();
    let ex: Vec<Example> = train.iter().map(Example::new).collect();
    let (hx, cx): (Vec<Example>, Vec<Example>) = (held.iter().map(Example::new).collect(), combos.iter().map(Example::new).collect());
    let hw_social = train.iter().filter(|p| p.source == "handwritten" && mix::social(p.frame.reply)).count();
    let use_social = hw_social >= mix::SOCIAL_MIN;
    let shares = mix::plan(&train, hw_social);
    let in_mix: Vec<&Example> = ex.iter().zip(&train).filter(|(_, p)| use_social || !mix::social(p.frame.reply)).map(|(e, _)| e).collect();
    let v = Vocab::build(in_mix.iter().flat_map(|e| [e.src.as_slice(), e.tgt.as_slice()]), o.min_count, o.vocab);
    let casing = casing(train.iter().filter(|p| matches!(p.source.as_str(), "simplewiki" | "handwritten")).map(|p| p.text.as_str()));
    save_casing(&o.out, &casing)?;
    if std::env::var_os("CONVERSE_CASING_ONLY").is_some() {
        say(format!("casing table: {} words", casing.len()));
        return Ok(());
    }
    let cfg = Config::small(v.len());
    let mut tr = Trainer::new(cfg, o.lr)?;
    if o.resume > 0 {
        // The optimizer's moments start again from zero; the weights and the order go on.
        tr.vars.load(o.out.join("model.safetensors"))?;
        say(format!("resuming from the step-{} checkpoint", o.resume));
    }
    let params = parameters(&tr.vars);
    say(format!("pairs {} (held-out {}, combos {}), vocab {}, parameters {params}, threads {}", train.len(), held.len(), combos.len(), v.len(), std::env::var("RAYON_NUM_THREADS").unwrap_or_else(|_| "all".into())));
    let (he, ce) = (spread(&hx, o.eval), spread(&cx, o.eval));
    let mut steps = 0;
    'epochs: for epoch in 0..o.epochs {
        let order: Vec<usize> = mix::epoch(&train, &shares, use_social, 17 + epoch as u64).into_iter().filter(|&i| fits(&ex[i])).collect();
        let batches = buckets(&order, &ex, o.batch, 31 + epoch as u64);
        say(format!("epoch {}: {} pairs, {} batches", epoch + 1, order.len(), batches.len()));
        tr.set_lr(o.lr * o.decay.powi(epoch as i32).max(0.125));
        let (mut sum, mut words, mut tick) = (0f64, 0usize, Instant::now());
        for (bi, b) in batches.iter().enumerate() {
            if steps < o.resume {
                steps += 1;
                continue;
            }
            let chunk: Vec<&Example> = b.iter().map(|&i| &ex[i]).collect();
            let (l, w) = tr.step(&chunk, &v)?;
            sum += l as f64 * w as f64;
            words += w;
            steps += 1;
            if steps % 200 == 0 {
                say(format!("  step {steps} ({}/{}) loss {:.3} {:.0} words/s, {:.0} s", bi + 1, batches.len(), sum / words as f64, words as f64 / tick.elapsed().as_secs_f64(), t0.elapsed().as_secs_f64()));
                (sum, words, tick) = (0.0, 0, Instant::now());
            }
            if steps % 2000 == 0 {
                save(&o.out, &tr.vars, &cfg, &v)?;
            }
            if o.max_steps > 0 && steps >= o.max_steps {
                break 'epochs;
            }
        }
        say(format!("  held-out loss {:.3}, combos {:.3}", loss(&tr.model, &he, &v, 64)?, loss(&tr.model, &ce, &v, 64)?));
    }
    save(&o.out, &tr.vars, &cfg, &v)?;
    // The name table goes with the model: chat reads the same written forms and kinds.
    for f in ["names.tsv", "spans.tsv", "countability.tsv"].iter().filter(|f| o.data.join(f).exists()) {
        fs::copy(o.data.join(f), o.out.join(f))?;
    }
    say(format!("final held-out loss {:.3}, combos {:.3}; {steps} steps, {:.0} s", loss(&tr.model, &he, &v, 64)?, loss(&tr.model, &ce, &v, 64)?, t0.elapsed().as_secs_f64()));
    let cased = peeso_converse::names::NameTable::load(&o.data.join("names.tsv")).unwrap_or_default();
    let mut md = String::from("# Conversational engine samples (greedy, held-out frames)\n\n| set | frame | reference | engine |\n|---|---|---|---|\n");
    for (name, set, pairs) in [("rare", &hx, &held), ("combo", &cx, &combos)] {
        let idx: Vec<usize> = (0..set.len()).filter(|&i| fits(&set[i])).collect();
        for &i in idx.iter().step_by((idx.len() / o.samples.max(1)).max(1)).take(o.samples) {
            let f = &pairs[i].frame;
            let out = decode(&tr.model, &v, &set[i].src, &[], Options { beam: 1, ..Default::default() })?;
            let said = out.first().map(|t| detokenise(t, &names(f, &cased, &casing))).unwrap_or_default();
            md.push_str(&format!("| {name} | `{}` | {} | {} |\n", set[i].src.join(" ").replace('|', "/"), pairs[i].text.replace('|', "/"), said.replace('|', "/")));
        }
    }
    fs::write(o.out.join("samples.md"), md)?;
    Ok(())
}
