//! `peeso-cli watch slice|run`: the Watching phase (see the `watch` crate).
//!   unzip -p data_Q1_2023.zip '*/2023-*.csv' | peeso-cli watch slice --models A,B --out slice
//!   peeso-cli watch run --slice slice --out watch.hdc --dataset "..." [--report report.md]
//!   peeso-cli watch drives --facts watch.hdc [--device /dev/sda] [--smartctl smartctl]

use std::io::{self, BufReader};
use std::path::PathBuf;

pub const USAGE: &str = "  peeso-cli watch slice --models <model,model,...> --out <slice>   (Backblaze daily CSVs on stdin)\n  peeso-cli watch run --slice <slice> --out watch.hdc --dataset <name> [--report <report.md>]\n  peeso-cli watch drives --facts watch.hdc [--device /dev/sda] [--smartctl <path>]   (runs smartctl -j -a, read-only)";

pub fn run(args: &[String]) -> io::Result<()> {
    let get = |flag: &str| args.iter().position(|a| a == flag).and_then(|i| args.get(i + 1)).cloned();
    let usage = || io::Error::other(format!("usage:\n{USAGE}"));
    match args.first().map(String::as_str) {
        Some("slice") => {
            let (Some(models), Some(out)) = (get("--models"), get("--out")) else { return Err(usage()) };
            let models: Vec<String> = models.split(',').map(|m| m.trim().to_string()).collect();
            let st = watch::slice::write(BufReader::with_capacity(1 << 20, io::stdin().lock()), &models, &PathBuf::from(&out))?;
            println!("{} rows, {} drives, {} failures ({} rows with a bad date skipped) -> {out}.rows", st.rows, st.drives, st.failures, st.skipped);
        }
        Some("run") => {
            let (Some(slice), Some(out), Some(dataset)) = (get("--slice"), get("--out"), get("--dataset")) else { return Err(usage()) };
            let report = watch::run::run(&PathBuf::from(slice), &PathBuf::from(&out), &dataset)?;
            match get("--report") {
                Some(p) => std::fs::write(p, &report)?,
                None => print!("{report}"),
            }
        }
        Some("drives") => {
            let Some(facts) = get("--facts") else { return Err(usage()) };
            let facts = watch::smart::Facts::open(&PathBuf::from(facts))?;
            let bin = get("--smartctl").unwrap_or_else(|| "smartctl".into());
            for line in watch::smart::check(&bin, get("--device").as_deref(), &facts)? {
                println!("{line}");
            }
        }
        _ => return Err(usage()),
    }
    Ok(())
}
