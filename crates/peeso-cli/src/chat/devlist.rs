//! `peeso-cli answer-dev`: the sweep over the dev list that sets the answering cut-offs.

use std::io;
use std::path::PathBuf;
use std::process;

use answer::{Answerer, Config, dev};

use super::{parse, peak_mb};

pub fn run_dev(args: &[String]) -> io::Result<()> {
    let o = parse(args);
    let tmp = std::env::temp_dir().join(format!("peeso_answer_dev_{}.hdc", process::id()));
    let mut a = Answerer::open_sources(&o.sources, &o.templates, &tmp, o.cfg)?;
    (a.knowledge.senses, a.knowledge.min_shared) = (o.senses, o.min_shared);
    a.knowledge.fairness = o.fairness.as_ref().map(|p| fairness::Check::open(p, &tmp)).transpose()?;
    let items = dev::load(&o.dev)?;
    let prepared = dev::prepare(&a, &items);
    let (best, mut rows) = dev::sweep(&prepared, o.cfg);
    println!("{} knowledge questions. Score = right - 2 wrong (mixed and don't know 0).\n", prepared.items.len());
    println!("plain | ratio | seed match | right | mixed | wrong | don't know | score\n---|---|---|---|---|---|---|---");
    let line = |c: &Config, n: &dev::Counts| format!("{:.1} | {:.1} | {:.2} | {} | {} | {} | {} | {:.0}", c.plain, c.ratio, c.seed_match, n.right, n.mixed, n.wrong, n.dont_know, n.score());
    rows.sort_by(|a, b| b.1.score().total_cmp(&a.1.score()).then(b.0.plain.total_cmp(&a.0.plain)).then(b.0.ratio.total_cmp(&a.0.ratio)).then(b.0.seed_match.total_cmp(&a.0.seed_match)));
    for (c, n) in rows.iter().take(15) {
        println!("{}", line(c, n));
    }
    println!("... ({} settings in all)", rows.len());
    for ratio in dev::RATIO_GRID {
        if let Some((c, n)) = rows.iter().find(|r| r.0.ratio == ratio) {
            println!("best with ratio {ratio:.1}: {}", line(c, n));
        }
    }
    let (strong, judged) = dev::strong_cutoff(&prepared, &best);
    println!("\nStrong-fact cut-off (single-source HasProperty facts shown, judged one by one): {strong} (in use: {})", answer::STRONG);
    println!("drawn property questions still waiting for a label (`?`): {}", dev::waiting(&o.dev).unwrap_or(0));
    for (q, ans, w, v) in &judged {
        println!("- {q} -> {ans}: weight {w:.2}, {}", v.name());
    }
    let (rt, rrows) = dev::sweep_recall(&mut a, &items)?;
    println!("\nrecall threshold | correct | wrong | don't know\n---|---|---|---");
    for r in &rrows {
        println!("{:.2} | {} | {} | {}", r.0, r.1, r.2, r.3);
    }
    println!("\nchosen: plain {:.1}, ratio {:.1}, seed match {:.2}, recall {rt:.2} (ties go to the more careful setting)", best.plain, best.ratio, best.seed_match);
    println!("\nPer question at the chosen setting:");
    for (item, intent, facts) in &prepared.items {
        let (shown, tier) = answer::choose(intent, facts, &best);
        let verdict = dev::judge(intent, &shown, tier, &item.expected).name();
        let names: Vec<String> = shown.iter().map(|f| format!("{} ({:.1}, {} src)", f.answer(), f.confidence(), f.sources)).collect();
        println!("- {} -> {verdict}: {}", item.question, names.join("; "));
    }
    // One-hop inheritance on the questions the chosen setting leaves at "I don't know".
    let mut inh = dev::Counts::default();
    println!("\nInheritance (one hop through IsA parents) on \"I don't know\" questions:");
    for (item, intent, facts) in &prepared.items {
        let (_, tier) = answer::choose(intent, facts, &best);
        if tier != answer::Tier::DontKnow || !o.inherit {
            continue;
        }
        let Some(h) = answer::inherit::inherit(&a.knowledge, &best, intent, &item.question) else { continue };
        let v = dev::judge(intent, &h.facts, answer::Tier::Inherited, &item.expected);
        dev::tally(&mut inh, v);
        let list: Vec<&str> = h.facts.iter().map(|f| f.answer()).collect();
        println!("- {} -> {} (as {}: {})", item.question, v.name(), h.parent.answer(), list.join(", "));
    }
    println!("inherited answers: {} right, {} mixed, {} wrong (each replaces a don't know; score change {:+.0})", inh.right, inh.mixed, inh.wrong, inh.score());
    let mut merges: Vec<String> = a.knowledge.merges.borrow().clone();
    merges.sort();
    merges.dedup();
    println!("\nSense merges (min shared facts {}): {}", o.min_shared, merges.len());
    for m in &merges {
        println!("- {m}");
    }
    for p in [".records", ".audit.log"].map(|x| PathBuf::from(format!("{}{x}", tmp.display()))).into_iter().chain([tmp.clone()]) {
        let _ = std::fs::remove_file(p);
    }
    eprintln!("peak memory {:.0} MB", peak_mb());
    Ok(())
}
