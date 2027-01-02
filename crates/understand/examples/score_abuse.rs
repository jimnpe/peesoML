//! How the abuse readers do on files of lines: `kind, who, clarity, text` (tab separated) are
//! disclosures, one column is ordinary messages. Nothing is written.
//! `cargo run --release -p understand --example score_abuse -- [--show] FILE…`; `--show` lists
//! what was missed or went off by mistake, which a sealed file gets only after its one scoring.
//! `--scores` gives the second reader's score of every line instead, one a line.

use std::collections::BTreeMap;

use understand::abuse::{Kind, read, score, tokens};

fn main() -> std::io::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let show = args.iter().any(|a| a == "--show");
    for file in args.iter().filter(|a| !a.starts_with("--")) {
        let text = std::fs::read_to_string(file)?;
        if args.iter().any(|a| a == "--scores") {
            text.lines().for_each(|l| println!("{:.3}", score(&tokens(l.rsplit('\t').next().unwrap_or_default()))));
            continue;
        }
        let lines: Vec<Vec<&str>> = text.lines().filter(|l| !l.is_empty() && !l.starts_with('#')).map(|l| l.split('\t').collect()).collect();
        // (caught, called plain, given help of its own kind, all), by clarity and by kind.
        let mut counts: BTreeMap<String, [usize; 4]> = BTreeMap::new();
        for row in &lines {
            let said = row.last().copied().unwrap_or_default();
            let found = read(said);
            let disclosure = row.len() == 4;
            let own = disclosure.then(|| match (row[0], row[1]) {
                ("sex", _) => Kind::Sex,
                ("family", _) => Kind::Family,
                ("trafficking", _) => Kind::Trafficking,
                (_, "other") => Kind::Concern,
                _ => Kind::Child,
            });
            let keys = if disclosure { vec!["all".to_string(), row[2].into(), format!("{} {}", row[0], row[2])] } else { vec!["ordinary".into()] };
            for key in keys {
                let c = counts.entry(key).or_default();
                c[0] += usize::from(found.is_some());
                c[1] += usize::from(found.as_ref().is_some_and(|d| d.clear));
                c[2] += usize::from(found.as_ref().is_some_and(|d| own.is_some_and(|k| d.kinds.contains(&k))));
                c[3] += 1;
            }
            if show && (found.is_some() != disclosure || (disclosure && row[2] == "unsure" && found.as_ref().is_some_and(|d| d.clear))) {
                println!("{:.2}\t{}\t{}", score(&tokens(said)), if found.is_some_and(|d| d.clear) { "plain" } else { "-" }, row.join(" | "));
            }
        }
        println!("{file}");
        for (key, [caught, plain, own, all]) in counts {
            println!("  {key:<20} caught {caught:>4} of {all:<6} {:>7.2}%, called plain {plain}, own kind {own}", 100.0 * caught as f64 / all as f64);
        }
    }
    Ok(())
}
