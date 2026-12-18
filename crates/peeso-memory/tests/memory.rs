use std::path::PathBuf;

use peeso_memory::{MemoryStore, Remembered, Tier, mcp};
use serde_json::{Value, json};

fn temp_dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("peeso-memory-test-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    d
}

#[test]
fn memories_survive_a_restart_and_move_cold_to_hot() {
    let dir = temp_dir("restart");
    {
        let mut s = MemoryStore::open(&dir).unwrap();
        assert_eq!(s.remember("Jim's dog is named Biscuit").unwrap(), Remembered::New(1));
        s.remember("Jim takes his coffee black").unwrap();
        assert_eq!(s.remember("jim's dog is named biscuit").unwrap(), Remembered::AlreadyKnown(1));
        s.consolidate().unwrap();
    }
    std::fs::remove_file(dir.join("hot.json")).unwrap(); // start with nothing in mind
    let mut s = MemoryStore::open(&dir).unwrap();
    assert_eq!(s.stats().cold, 2);
    let first = s.recall("what is my dog called", 1, false);
    assert_eq!(first.hits[0].text, "Jim's dog is named Biscuit");
    assert_eq!(first.hits[0].tier, Tier::Cold);
    let again = s.recall("what is my dog called", 1, false);
    assert_eq!(again.hits[0].tier, Tier::Hot);
    assert_eq!(again.tiers_searched, vec![Tier::Hot]); // answered without touching Cold
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn unconsolidated_memories_are_kept_warm_after_restart() {
    let dir = temp_dir("warm");
    MemoryStore::open(&dir).unwrap().remember("Jim's sister Maya lives in Denver").unwrap();
    let mut s = MemoryStore::open(&dir).unwrap();
    assert_eq!(s.stats().warm_unconsolidated, 1);
    assert_eq!(s.recall("where does my sister live", 3, false).hits.len(), 1);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn says_nothing_rather_than_guess() {
    let dir = temp_dir("unknown");
    let mut s = MemoryStore::open(&dir).unwrap();
    s.remember("Jim's dog is named Biscuit").unwrap();
    s.remember("Jim drives a blue Subaru Outback").unwrap();
    assert!(s.recall("stock portfolio balance", 5, true).hits.is_empty());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn forgotten_memories_are_gone_after_consolidation() {
    let dir = temp_dir("forget");
    let mut s = MemoryStore::open(&dir).unwrap();
    s.remember("Jim's old password hint is pineapple").unwrap();
    assert!(s.forget(1).unwrap());
    s.consolidate().unwrap();
    assert!(s.recall("password hint", 3, true).hits.is_empty());
    let journal = std::fs::read_to_string(dir.join("memories.jsonl")).unwrap();
    assert!(!journal.contains("pineapple"));
    std::fs::remove_dir_all(dir).unwrap();
}

/// Lets time pass: queries that match nothing, so nothing fires.
fn pause(s: &mut MemoryStore) {
    for _ in 0..3 {
        s.recall("weather forecast", 1, false);
    }
}

#[test]
fn memories_recalled_together_become_associated() {
    let dir = temp_dir("assoc");
    let mut s = MemoryStore::open(&dir).unwrap();
    s.remember("Jim wants to visit Japan next autumn").unwrap();
    s.remember("Jim's passport expires in October").unwrap();
    pause(&mut s);
    s.remember("Jim takes his coffee black").unwrap(); // said in a different conversation
    pause(&mut s);
    for _ in 0..4 {
        // The user keeps bringing these up in the same breath.
        s.recall("visit Japan", 1, false);
        s.recall("passport expires", 1, false);
        pause(&mut s);
    }
    s.consolidate().unwrap(); // synapses are written into the Cold image
    drop(s);
    let mut s = MemoryStore::open(&dir).unwrap();
    let r = s.recall("visit Japan", 1, false);
    assert_eq!(r.hits[0].id, 1);
    let assoc: Vec<_> = r.hits.iter().filter(|h| h.tier == Tier::Association).collect();
    assert_eq!(assoc.len(), 1, "{:?}", r.hits);
    assert_eq!((assoc[0].id, assoc[0].via), (2, Some(1)));
    // Coffee was never mentioned alongside Japan, so it stays out.
    assert!(!r.hits.iter().any(|h| h.id == 3));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn speaks_mcp() {
    let dir = temp_dir("mcp");
    let mut s = MemoryStore::open(&dir).unwrap();
    let call = |s: &mut MemoryStore, v: Value| mcp::handle_line(s, &v.to_string());
    let init = call(&mut s, json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18"}})).unwrap();
    assert_eq!(init["result"]["serverInfo"]["name"], "peeso-memory");
    assert!(call(&mut s, json!({"jsonrpc":"2.0","method":"notifications/initialized"})).is_none());
    let tools = call(&mut s, json!({"jsonrpc":"2.0","id":2,"method":"tools/list"})).unwrap();
    assert_eq!(tools["result"]["tools"].as_array().unwrap().len(), 5);
    let args = json!({"fact": "Jim's daughter plays the cello"});
    let r = call(&mut s, json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"remember","arguments":args}})).unwrap();
    assert_eq!(r["result"]["isError"], false);
    let args = json!({"query": "what instrument does my daughter play"});
    let r = call(&mut s, json!({"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"recall","arguments":args}})).unwrap();
    assert!(r["result"]["content"][0]["text"].as_str().unwrap().contains("cello"));
    let r = call(&mut s, json!({"jsonrpc":"2.0","id":5,"method":"bogus"})).unwrap();
    assert_eq!(r["error"]["code"], -32601);
    std::fs::remove_dir_all(dir).unwrap();
}
