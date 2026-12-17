//! `wonder learn`: Phase 3 sequence learning and its held-out report.

use std::fmt::Write as _;
use std::io;
use std::path::PathBuf;
use std::process;

use wonder::encode::memory::{ConceptMemory, DEFAULT_FUZZY_THRESHOLD};
use wonder::fetch::DataPaths;
use wonder::sequence::train::{Checkpoint, LearnOptions, LearnPaths, LearnReport, learn};

use crate::{parse_num, print_usage, value};

fn row(c: &Checkpoint) -> String {
    let s = &c.scores;
    format!(
        "| {} | {} | {:.4} | {:.4} | {:.4} | {:.4} | {:.4} | {:.3} | {:.3} | {:.3} | {:.3} | {:+.4} ± {:.4} | {:+.4} ± {:.4} |",
        c.books, c.pairs, s.model_raw.similarity(), s.model.similarity(), s.random.similarity(), s.frequent.similarity(),
        s.previous.similarity(), s.model.recall(), s.random.recall(), s.frequent.recall(), s.previous.recall(),
        s.vs_random.mean(), 2.0 * s.vs_random.std_err(), s.vs_frequent.mean(), 2.0 * s.vs_frequent.std_err(),
    )
}

pub fn format_learn_report(r: &LearnReport, opts: &LearnOptions) -> String {
    let mut s = String::new();
    let steps = r.checkpoints.last().map_or(0, |c| c.scores.model.steps);
    let _ = writeln!(
        s,
        "{} training books, {} held-out books ({:?}, {} predictions); IDF over {} training paragraphs; {} candidate concepts; context {} paragraphs; K = {}; replay reservoir {} pairs.\n",
        r.train_books, r.held_out_books.len(), r.held_out_books, steps, r.idf_paragraphs, r.candidates, opts.context_len, opts.top_k, r.reservoir_len
    );
    let _ = writeln!(s, "Similarity = Hamming similarity to the real next paragraph's vector (0.5 = unrelated). Recall = share of the next paragraph's concepts among the K predicted (previous paragraph: all its concepts). Differences are the model's cleaned-up prediction minus the baseline, ± 2 standard errors.\n");
    let _ = writeln!(s, "| books read | pairs | model raw sim | model sim | random sim | most-frequent sim | previous-paragraph sim | model recall | random recall | most-frequent recall | previous recall | model − random | model − most-frequent |");
    let _ = writeln!(s, "|---|---|---|---|---|---|---|---|---|---|---|---|---|");
    for c in &r.checkpoints {
        let _ = writeln!(s, "{}", row(c));
    }
    if let Some(last) = r.checkpoints.last() {
        let sc = &last.scores;
        let verdict = |name: &str, beats: bool, rate: f64| {
            format!("- vs {name}: {} (model better on {:.0}% of predictions)\n", if beats { "beats it" } else { "does NOT beat it" }, rate * 100.0)
        };
        s.push_str("\nVerdict at the end of training (similarity, more than 2 standard errors):\n");
        s.push_str(&verdict("random concepts", sc.vs_random.beats(), sc.vs_random.win_rate()));
        s.push_str(&verdict("most-frequent concepts", sc.vs_frequent.beats(), sc.vs_frequent.win_rate()));
        let _ = writeln!(
            s,
            "- concept recall@{}: model {:.3}, random {:.3}, most-frequent {:.3}",
            opts.top_k, sc.model.recall(), sc.random.recall(), sc.frequent.recall()
        );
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
            "--seed" => opts.seed = parse_num(v, flag),
            "--context" => opts.context_len = parse_num(v, flag),
            "--top-k" => opts.top_k = parse_num(v, flag),
            "--checkpoint-books" => opts.checkpoint_books = parse_num(v, flag),
            "--max-books" => opts.max_books = parse_num(v, flag),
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
    let refs: Vec<&std::path::Path> = images.iter().map(PathBuf::as_path).collect();
    let memory = ConceptMemory::open(&refs, DEFAULT_FUZZY_THRESHOLD)?;
    let paths = DataPaths::new(&data_dir);
    let learn_paths = LearnPaths::new(&paths.root);
    let report = learn(&memory, &paths.encoded_dir, &learn_paths, &opts, |c| eprintln!("{}", row(c)))?;
    let text = format_learn_report(&report, &opts);
    std::fs::write(paths.root.join("learn_report.md"), &text)?;
    print!("{text}");
    Ok(())
}
