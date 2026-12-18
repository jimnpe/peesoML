//! `peeso-memory` CLI. With no command it serves MCP on stdio (what LLM apps launch).
//!
//! ```text
//! peeso-memory [--dir PATH] [serve]
//! peeso-memory [--dir PATH] remember "Jim's dog is named Biscuit"
//! peeso-memory [--dir PATH] recall "dog name" [--limit 5] [--exhaustive]
//! peeso-memory [--dir PATH] forget 7 | stats | consolidate
//! peeso-memory bench [--n 20000]
//! ```

use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Instant;

use peeso_memory::{MemoryStore, Remembered, mcp};

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("peeso-memory: {e}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), String> {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let dir = take_opt(&mut args, "--dir").map_or_else(MemoryStore::default_dir, PathBuf::from);
    let limit = take_opt(&mut args, "--limit").and_then(|v| v.parse().ok()).unwrap_or(5);
    let n = take_opt(&mut args, "--n").and_then(|v| v.parse().ok()).unwrap_or(20_000);
    let exhaustive = take_flag(&mut args, "--exhaustive");
    let cmd = args.first().cloned().unwrap_or_else(|| "serve".into());
    let rest = args.get(1..).unwrap_or_default().join(" ");
    if cmd == "bench" {
        return bench(n).map_err(|e| e.to_string());
    }
    let mut store = MemoryStore::open(&dir).map_err(|e| format!("open {}: {e}", dir.display()))?;
    match cmd.as_str() {
        "serve" => mcp::serve(&mut store).map_err(|e| e.to_string())?,
        "remember" => match store.remember(&rest).map_err(|e| e.to_string())? {
            Remembered::New(id) => println!("Remembered as #{id}."),
            Remembered::AlreadyKnown(id) => println!("Already known as #{id}; reinforced."),
        },
        "recall" => println!("{}", mcp::format_report(&store.recall(&rest, limit, exhaustive))),
        "forget" => {
            let id: u64 = rest.trim().parse().map_err(|_| "forget needs a memory id")?;
            let ok = store.forget(id).map_err(|e| e.to_string())?;
            println!("{}", if ok { format!("Forgot #{id}.") } else { format!("No memory #{id}.") });
        }
        "stats" => println!("{}", mcp::format_stats(&store)),
        "consolidate" => {
            let k = store.consolidate().map_err(|e| e.to_string())?;
            println!("Cold image now holds {k} memories.");
        }
        other => return Err(format!("unknown command `{other}` (serve, remember, recall, forget, stats, consolidate, bench)")),
    }
    Ok(())
}

fn take_opt(args: &mut Vec<String>, name: &str) -> Option<String> {
    let i = args.iter().position(|a| a == name)?;
    args.remove(i);
    (i < args.len()).then(|| args.remove(i))
}

fn take_flag(args: &mut Vec<String>, name: &str) -> bool {
    let found = args.iter().position(|a| a == name);
    found.map(|i| args.remove(i)).is_some()
}

/// Fills a throwaway store with `n` synthetic facts, then times the same question asked cold
/// (first time: full Cold scan) and again (answered from Hot without touching Cold).
fn bench(n: usize) -> std::io::Result<()> {
    let dir = std::env::temp_dir().join(format!("peeso-memory-bench-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut store = MemoryStore::open(&dir)?;
    let people = ["alice", "bob", "carmen", "deshawn", "emeka", "fatima", "gustavo", "hana", "ivan", "jun"];
    let things = ["guitar", "bicycle", "sourdough", "telescope", "kayak", "chess", "pottery", "violin", "garden", "drone"];
    let places = ["lisbon", "osaka", "denver", "nairobi", "oslo", "lima", "hanoi", "perth", "quebec", "tunis"];
    let facts: Vec<String> = (0..n)
        .map(|i| {
            format!(
                "{} {} bought a {} in {} during week {}",
                people[i % 10], people[(i / 10) % 10], things[(i / 100) % 10], places[(i / 1000) % 10], i
            )
        })
        .collect();
    let mut facts_ref: Vec<&str> = facts.iter().map(String::as_str).collect();
    let target = "Jim's dog is named Biscuit and loves the beach";
    facts_ref.insert(n / 2, target);
    let t = Instant::now();
    store.import(facts_ref)?;
    println!("imported {} memories in {:.2?}", n + 1, t.elapsed());
    let st = store.stats();
    println!("cold image: {} bytes ({:.1} MiB)", st.cold_bytes, st.cold_bytes as f64 / 1_048_576.0);

    // Restart so nothing is in RAM: a brand-new session.
    drop(store);
    let mut store = MemoryStore::open(&dir)?;
    for round in ["first ask (cold)", "second ask (hot)", "third ask (hot)"] {
        let r = store.recall("what is my dog called", 1, false);
        let top = r.hits.first().map_or("nothing".into(), |h| format!("#{} via {} tier: {}", h.id, h.tier.as_str(), h.text));
        println!("{round:>18}: {:>6} us, {:>6} vectors compared -> {top}", r.micros, r.vectors_compared);
    }
    let r = store.recall("what is my dog called", 1, true);
    println!("{:>18}: {:>6} us, {:>6} vectors compared (same answer, every tier)", "full scan", r.micros, r.vectors_compared);
    let r = store.recall("favourite submarine sandwich", 3, false);
    println!("{:>18}: {} (unknown fact -> no guess)", "unknown question", if r.hits.is_empty() { "nothing returned" } else { "RETURNED SOMETHING" });
    drop(store);
    std::fs::remove_dir_all(&dir)
}
