//! A minimal Model Context Protocol server over stdio (newline-delimited JSON-RPC 2.0).
//! Any MCP client (Claude Code, Claude Desktop, Cursor, LM Studio, ...) can use it, so the
//! language model on the other end gets permanent memory without changing the model.

use std::io::{self, BufRead, Write};

use serde_json::{Value, json};

use crate::{MemoryStore, Remembered, recall::RecallReport};

const INSTRUCTIONS: &str = "Permanent memory for this user, stored on their own machine. \
At the start of a conversation, and whenever the user refers to something from the past, call \
`recall` with the key words. Whenever the user tells you a durable fact, preference, decision \
or plan, call `remember` with one short self-contained sentence (e.g. \"Jim's dog is named \
Biscuit\"), and include the plain category word too (\"Jim's car is a blue Subaru\", \
\"Jim's food allergy: peanuts\"). Matching is by words, not meaning: recall with the words \
the fact would contain, and try a second wording if the first finds nothing. \
If recall returns nothing, say you don't know; never invent a memory.";

fn tool_list() -> Value {
    json!([
        {"name": "remember",
         "description": "Store one durable fact about the user or their work. One short, self-contained sentence per call.",
         "inputSchema": {"type": "object", "properties": {"fact": {"type": "string"}}, "required": ["fact"]}},
        {"name": "recall",
         "description": "Search permanent memory (hot -> warm -> cold tiers). Returns matching memories with ids, or says nothing matched.",
         "inputSchema": {"type": "object", "properties": {
             "query": {"type": "string", "description": "Key words the memory would contain"},
             "limit": {"type": "integer", "minimum": 1, "maximum": 20, "default": 5},
             "exhaustive": {"type": "boolean", "default": false, "description": "Scan every tier even if hot/warm already answered"}},
          "required": ["query"]}},
        {"name": "forget",
         "description": "Permanently delete a memory by id (from recall results).",
         "inputSchema": {"type": "object", "properties": {"id": {"type": "integer"}}, "required": ["id"]}},
        {"name": "memory_stats",
         "description": "How many memories are in each tier (hot / warm / cold) and how many associations were learned.",
         "inputSchema": {"type": "object", "properties": {}}},
        {"name": "consolidate",
         "description": "Write new memories and learned associations into the cold image (like sleep). Runs automatically on exit.",
         "inputSchema": {"type": "object", "properties": {}}}
    ])
}

/// Serves MCP on stdin/stdout until stdin closes, then consolidates.
pub fn serve(store: &mut MemoryStore) -> io::Result<()> {
    let stdin = io::stdin();
    let mut out = io::stdout().lock();
    for line in stdin.lock().lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        if let Some(resp) = handle_line(store, &line) {
            writeln!(out, "{resp}")?;
            out.flush()?;
        }
    }
    store.consolidate()?;
    Ok(())
}

/// Handles one JSON-RPC message; `None` for notifications.
pub fn handle_line(store: &mut MemoryStore, line: &str) -> Option<Value> {
    let Ok(msg) = serde_json::from_str::<Value>(line) else {
        return Some(json!({"jsonrpc": "2.0", "id": null, "error": {"code": -32700, "message": "parse error"}}));
    };
    let id = msg.get("id").cloned()?; // no id: a notification, never answered
    let method = msg["method"].as_str().unwrap_or_default();
    let result = match method {
        "initialize" => Ok(json!({
            "protocolVersion": msg["params"]["protocolVersion"].as_str().unwrap_or("2025-06-18"),
            "capabilities": {"tools": {}},
            "serverInfo": {"name": "peeso-memory", "version": env!("CARGO_PKG_VERSION")},
            "instructions": INSTRUCTIONS
        })),
        "ping" => Ok(json!({})),
        "tools/list" => Ok(json!({"tools": tool_list()})),
        "tools/call" => Ok(call_tool(store, &msg["params"]["name"], &msg["params"]["arguments"])),
        _ => Err(json!({"code": -32601, "message": format!("method not found: {method}")})),
    };
    Some(match result {
        Ok(r) => json!({"jsonrpc": "2.0", "id": id, "result": r}),
        Err(e) => json!({"jsonrpc": "2.0", "id": id, "error": e}),
    })
}

fn call_tool(store: &mut MemoryStore, name: &Value, args: &Value) -> Value {
    let outcome: Result<String, String> = match name.as_str().unwrap_or_default() {
        "remember" => match args["fact"].as_str() {
            None => Err("missing `fact`".into()),
            Some(f) => match store.remember(f) {
                Ok(Remembered::New(id)) => Ok(format!("Remembered as #{id} (now in hot memory).")),
                Ok(Remembered::AlreadyKnown(id)) => Ok(format!("Already known as #{id}; reinforced it.")),
                Err(e) => Err(e.to_string()),
            },
        },
        "recall" => match args["query"].as_str() {
            None => Err("missing `query`".into()),
            Some(q) => {
                let limit = args["limit"].as_u64().unwrap_or(5).clamp(1, 20) as usize;
                let report = store.recall(q, limit, args["exhaustive"].as_bool().unwrap_or(false));
                Ok(format_report(&report))
            }
        },
        "forget" => match args["id"].as_u64() {
            None => Err("missing `id`".into()),
            Some(id) => match store.forget(id) {
                Ok(true) => Ok(format!("Forgot #{id}.")),
                Ok(false) => Err(format!("No memory #{id}.")),
                Err(e) => Err(e.to_string()),
            },
        },
        "memory_stats" => Ok(format_stats(store)),
        "consolidate" => store
            .consolidate()
            .map(|n| format!("Consolidated: cold image now holds {n} memories."))
            .map_err(|e| e.to_string()),
        other => Err(format!("unknown tool: {other}")),
    };
    let (text, is_error) = match outcome {
        Ok(t) => (t, false),
        Err(t) => (t, true),
    };
    json!({"content": [{"type": "text", "text": text}], "isError": is_error})
}

pub fn format_report(r: &RecallReport) -> String {
    let searched: Vec<&str> = r.tiers_searched.iter().map(|t| t.as_str()).collect();
    let mut s = String::new();
    if r.hits.is_empty() {
        s.push_str("No memory matches. (Don't guess: tell the user you don't know.)\n");
    }
    for h in &r.hits {
        let conf = if h.confident { "" } else { ", weak match" };
        match h.via {
            Some(via) => s.push_str(&format!("#{} [association of #{via}] {}\n", h.id, h.text)),
            None => s.push_str(&format!(
                "#{} [{} tier, similarity {:.3}{conf}] {}\n",
                h.id, h.tier.as_str(), h.similarity, h.text
            )),
        }
    }
    s.push_str(&format!(
        "(searched {}; compared {} vectors in {} us)",
        searched.join(" -> "),
        r.vectors_compared,
        r.micros
    ));
    s
}

pub fn format_stats(store: &MemoryStore) -> String {
    let st = store.stats();
    format!(
        "memories: {}\nhot: {}/64 (mlock pinned: {})\nwarm: {} in RAM ({} not yet consolidated)\ncold: {} in {} ({} bytes)\nassociation synapses in RAM: {}",
        st.memories, st.hot, st.hot_pinned, st.warm, st.warm_unconsolidated, st.cold,
        st.dir.join("memories.hdc").display(), st.cold_bytes, st.synapses
    )
}
