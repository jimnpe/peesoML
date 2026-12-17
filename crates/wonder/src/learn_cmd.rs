//! `wonder learn`: Phase 3 sequence learning and its held-out report.

use std::fmt::Write as _;
use std::io;
use std::path::PathBuf;
use std::process;

use wonder::encode::memory::{ConceptMemory, DEFAULT_FUZZY_THRESHOLD};
use wonder::fetch::DataPaths;
use wonder::sequence::evaluate::{Paired, Score, Scores};
use wonder::sequence::train::{Checkpoint, LearnOptions, LearnPaths, LearnReport, learn};

use crate::{parse_num, print_usage, value};

/// The predictor the report is about: the Phase 3b transitions, or the Phase 3 vector.
fn primary(s: &Scores, with_3b: bool) -> (&Score, [&Paired; 3]) {
    if with_3b {
        (&s.transition, [&s.transition_vs_random, &s.transition_vs_frequent, &s.transition_vs_previous])
    } else {
        (&s.model, [&s.vs_random, &s.vs_frequent, &s.vs_previous])
    }
}

fn row(c: &Checkpoint, with_3b: bool) -> String {
    let s = &c.scores;
    let (p, d) = primary(s, with_3b);
    let mut r = format!(
        "| {} | {} | {:.4} | {:.4} | {:.4} | {:.4} | {:.3} | {:.3} | {:.3} | {:+.4} ± {:.4} |",
        c.books, c.pairs, p.similarity(), s.random.similarity(), s.frequent.similarity(), s.previous.similarity(),
        p.recall(), s.frequent.recall(), s.previous_k.recall(), d[2].mean(), 2.0 * d[2].std_err(),
    );
    if with_3b {
        r.push_str(&format!(" {} entries, {:.1} MB |", c.transition_entries, c.transition_bytes as f64 / 1e6));
    }
    r
}

fn diff(p: &Paired) -> String {
    format!("{:+.4} ± {:.4} (better on {:.0}%)", p.mean(), 2.0 * p.std_err(), p.win_rate() * 100.0)
}

pub fn format_learn_report(r: &LearnReport, opts: &LearnOptions, with_3b: bool, footprint: &str) -> String {
    let mut s = String::new();
    let Some(last) = r.checkpoints.last() else { return "no training books\n".to_string() };
    let sc = &last.scores;
    let (p, d) = primary(sc, with_3b);
    let who = if with_3b { "3b" } else { "superposed vector" };
    let _ = writeln!(
        s,
        "{} training books, {} held-out books ({:?}), {} held-out predictions; IDF over {} training paragraphs; {} candidate concepts; K = {}; context {} paragraphs; replay reservoir {} pairs.",
        r.train_books, r.held_out_books.len(), r.held_out_books, sc.model.steps, r.idf_paragraphs, r.candidates, opts.top_k,
        opts.context_len, r.reservoir_len
    );
    if with_3b {
        let t = &opts.transitions;
        let _ = writeln!(s, "Phase 3b transitions: top {} next concepts per concept, decay {} per update, carryover weight {}.", t.top_n, t.decay, t.carry);
    }
    let _ = writeln!(s, "Footprint: {footprint}\n");
    let _ = writeln!(s, "Similarity = Hamming similarity of the predictor's paragraph vector to the real next paragraph's vector (0.5 = unrelated). Recall@K = share of the next paragraph's concepts among the predicted ones. ± is 2 standard errors of the paired per-prediction difference.\n");
    let _ = writeln!(s, "| predictor | similarity | precision | recall | {who} minus this (similarity) |\n|---|---|---|---|---|");
    let mut rows: Vec<(&str, &Score, Option<&Paired>)> = Vec::new();
    if with_3b {
        rows.push(("**3b transitions + carryover** (10 concepts)", &sc.transition, None));
    }
    rows.push(("Phase 3 superposed vector, cleaned up (10 concepts)", &sc.model, None));
    rows.push(("Phase 3 superposed vector, raw", &sc.model_raw, None));
    rows.push(("random concepts (10)", &sc.random, Some(d[0])));
    rows.push(("most-frequent concepts (10)", &sc.frequent, Some(d[1])));
    rows.push(("repeat previous paragraph (all its concepts)", &sc.previous, Some(d[2])));
    rows.push(("repeat previous paragraph, top 10 by IDF", &sc.previous_k, None));
    for (name, score, dd) in rows {
        let (pr, rc) = if score.predicted == 0 { (String::new(), String::new()) } else { (format!("{:.3}", score.precision()), format!("{:.3}", score.recall())) };
        let _ = writeln!(s, "| {name} | {:.4} | {pr} | {rc} | {} |", score.similarity(), dd.map_or(String::new(), diff));
    }
    let _ = writeln!(
        s,
        "\nOver training (held-out):\n\n| books read | pairs | {who} sim | random sim | most-frequent sim | previous sim | {who} recall | most-frequent recall | previous top-10 recall | {who} − previous |{}\n|---|---|---|---|---|---|---|---|---|---|{}",
        if with_3b { " 3b footprint |" } else { "" },
        if with_3b { "---|" } else { "" }
    );
    for c in &r.checkpoints {
        let _ = writeln!(s, "{}", row(c, with_3b));
    }
    let beats = |p: &Paired| if p.beats() { "beats" } else { "does NOT beat" };
    let _ = writeln!(
        s,
        "\nVerdict (similarity, more than 2 standard errors): the {who} {} random, {} most-frequent, {} repeat-previous. Recall@10: {:.3}.",
        beats(d[0]), beats(d[1]), beats(d[2]), p.recall()
    );
    s
}

pub fn run_learn(args: &[String]) -> io::Result<()> {
    let mut data_dir = PathBuf::from("wonder_data");
    let mut images: Vec<PathBuf> = Vec::new();
    let mut opts = LearnOptions::default();
    let mut with_3b = false;
    let mut i = 0;
    while i < args.len() {
        let flag = args[i].as_str();
        if flag == "--with-3b" {
            with_3b = true;
            i += 1;
            continue;
        }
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
            "--top-n" => opts.transitions.top_n = parse_num(v, flag),
            "--decay" => opts.transitions.decay = parse_num(v, flag),
            "--carry" => opts.transitions.carry = parse_num(v, flag),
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
    let report = learn(&memory, &paths.encoded_dir, &learn_paths, &opts, |c| eprintln!("{}", row(c, with_3b)))?;
    let size = |p: &std::path::Path| std::fs::metadata(p).map_or(0, |m| m.len());
    let mut footprint = format!(
        "wonder.hdc {} KB + counters {} KB, replay reservoir {:.1} MB",
        size(&learn_paths.overlay) / 1024,
        size(&wonder::sequence::SequenceMemory::counters_path(&learn_paths.overlay)) / 1024,
        size(&learn_paths.replay) as f64 / 1e6
    );
    if with_3b {
        footprint.push_str(&format!(", transitions {:.1} MB", size(&learn_paths.transitions) as f64 / 1e6));
    }
    let text = format_learn_report(&report, &opts, with_3b, &footprint);
    std::fs::write(paths.root.join("learn_report.md"), &text)?;
    print!("{text}");
    Ok(())
}
