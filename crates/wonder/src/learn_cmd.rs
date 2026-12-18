//! `wonder learn`: neuron transition memory, the comparison arm, and the held-out report.

use std::fmt::Write as _;
use std::io;
use std::path::PathBuf;
use std::process;

use wonder::fetch::DataPaths;
use wonder::sequence::evaluate::MeanSe;
use wonder::sequence::open_concepts;
use wonder::sequence::train::{CarryChoice, Checkpoint, LearnOptions, LearnPaths, LearnReport, learn};

use crate::{parse_num, print_usage, value};

fn row(c: &Checkpoint) -> String {
    format!(
        "| {} | {} | {} | {} | {} | {:.1} MB | {} | {:.0} MB |",
        c.books, c.pairs, c.neurons, c.splits, c.merges, c.neuron_bytes as f64 / 1e6, c.transition_entries, c.peak_rss_mb
    )
}

fn carry_text(c: &CarryChoice) -> String {
    let mut s = format!(
        "Carryover weight chosen on the dev split ({} predictions; mean similarity per weight):\n\n| weight | neurons | counts |\n|---|---|---|\n",
        c.dev_items
    );
    for (w, n, k) in &c.table {
        let _ = writeln!(s, "| {w:.1} | {n:.5} | {k:.5} |");
    }
    let _ = writeln!(s, "\nChosen: neurons {:.1}, counts {:.1}.", c.neurons, c.counts);
    s
}

fn ms(m: &MeanSe) -> String {
    format!("{:.4} ± {:.4}", m.mean, m.se)
}

pub fn format_learn_report(r: &LearnReport, opts: &LearnOptions, footprint: &str) -> String {
    let mut s = String::new();
    let n = &opts.neurons;
    let _ = writeln!(
        s,
        "{} training books, {} dev books {:?}, {} held-out books {:?}, {} held-out predictions; IDF over {} training paragraphs; {} candidate concepts; K = {}.",
        r.train_books, r.dev_books.len(), r.dev_books, r.held_out_books.len(), r.held_out_books, r.held_items, r.idf_paragraphs,
        r.candidates, opts.top_k
    );
    let _ = writeln!(
        s,
        "Neurons: started with {}, ended with {} (peak {}; cap {} = {}% of {} concepts), {} splits, {} merges. Routing by {} vectors to the {} nearest neurons; window {} writes; keys = {} highest-IDF concepts; split above crosstalk {}; merge after {} idle pairs.",
        r.neurons_start, r.neurons, r.neurons_peak, r.neuron_cap, n.cap_percent, r.candidates, r.splits, r.merges,
        if r.routing_indexed { "random-indexing" } else { "atomic" }, n.route, n.window, n.keys, n.split_crosstalk, n.idle_pairs
    );
    let _ = writeln!(s, "Comparison arm: top {} next concepts per concept, decay {}.", opts.transitions.top_n, opts.transitions.decay);
    let _ = writeln!(s, "Footprint: {footprint}. Training peak memory {:.0} MB (budget {:.0} MB).\n", r.peak_rss_mb, opts.memory_budget_mb);
    s.push_str(&carry_text(&r.carry));
    let _ = writeln!(
        s,
        "\nHeld-out books (± is one standard error; new-concept recall counts only next-paragraph concepts not in the current one):\n\n| predictor | similarity | recall@{k} | new-concept recall@{k} | neurons minus this (similarity) |\n|---|---|---|---|---|",
        k = opts.top_k
    );
    for p in &r.summary {
        let d = if p.name == "model" { String::new() } else { format!("{:+.4} ± {:.4}", p.model_minus.mean, p.model_minus.se) };
        let _ = writeln!(s, "| {} | {} | {} | {} | {d} |", p.name, ms(&p.similarity), ms(&p.recall), ms(&p.new_recall));
    }
    if let Some(prev) = r.summary.iter().find(|p| p.name == "repeat_previous") {
        let m = &prev.model_minus;
        let _ = writeln!(
            s,
            "\nVerdict: the neurons {} repeat-previous by more than 2 standard errors ({:+.4}, 2 SE = {:.4}).",
            if m.mean > 2.0 * m.se { "beat" } else { "do NOT beat" }, m.mean, 2.0 * m.se
        );
    }
    let _ = writeln!(s, "\nOver training:\n\n| books | pairs | neurons | splits | merges | neuron memory | count entries | peak memory |\n|---|---|---|---|---|---|---|---|");
    for c in &r.checkpoints {
        let _ = writeln!(s, "{}", row(c));
    }
    s
}

pub fn run_learn(args: &[String]) -> io::Result<()> {
    let mut data_dir = PathBuf::from("wonder_data");
    let mut images: Vec<PathBuf> = Vec::new();
    let mut opts = LearnOptions::default();
    let mut i = 0;
    while i < args.len() {
        let flag = args[i].as_str();
        let v = value(args, i, flag);
        match flag {
            "--data-dir" => data_dir = PathBuf::from(v),
            "--concepts" => images.push(PathBuf::from(v)),
            "--held-out-percent" => opts.held_out_percent = parse_num(v, flag),
            "--dev-percent" => opts.dev_percent = parse_num(v, flag),
            "--seed" => opts.seed = parse_num(v, flag),
            "--context" => opts.context_len = parse_num(v, flag),
            "--top-k" => opts.top_k = parse_num(v, flag),
            "--checkpoint-books" => opts.checkpoint_books = parse_num(v, flag),
            "--max-books" => opts.max_books = parse_num(v, flag),
            "--top-n" => opts.transitions.top_n = parse_num(v, flag),
            "--decay" => opts.transitions.decay = parse_num(v, flag),
            "--memory-budget-mb" => opts.memory_budget_mb = parse_num(v, flag),
            other => {
                eprintln!("Unknown option: {other}");
                print_usage();
                process::exit(2);
            }
        }
        i += 2;
    }
    if images.is_empty() {
        images.push(PathBuf::from("base.hdc"));
    }
    if opts.context_len == 0 || opts.top_k == 0 || opts.log_every == 0 || opts.checkpoint_books == 0 {
        eprintln!("--context, --top-k and --checkpoint-books must be at least 1");
        process::exit(2);
    }
    let memory = open_concepts(&images)?;
    let paths = DataPaths::new(&data_dir);
    let learn_paths = LearnPaths::new(&paths.root);
    eprintln!("| books | pairs | neurons | splits | merges | neuron memory | count entries | peak memory |");
    let report = learn(&memory, &paths.encoded_dir, &learn_paths, &opts, |c| eprintln!("{}", row(c)), |c| {
        eprintln!("{}(logged to {} before scoring the held-out books)", carry_text(c), learn_paths.carry.display());
    })?;
    let size = |p: &std::path::Path| std::fs::metadata(p).map_or(0, |m| m.len());
    let footprint = format!(
        "wonder.hdc {} KB + neurons sidecar {:.1} MB, counts {:.1} MB, replay reservoir {:.1} MB",
        size(&learn_paths.overlay) / 1024,
        size(&wonder::sequence::neurons::Frozen::sidecar_path(&learn_paths.overlay)) as f64 / 1e6,
        size(&learn_paths.transitions) as f64 / 1e6,
        size(&learn_paths.replay) as f64 / 1e6
    );
    let text = format_learn_report(&report, &opts, &footprint);
    std::fs::write(paths.root.join("learn_report.md"), &text)?;
    print!("{text}");
    Ok(())
}
