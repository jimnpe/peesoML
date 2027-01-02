//! `peeso-cli serve --api`, with the real program over a real connection: the same answers as
//! `chat`, two accounts that never see each other's facts (also at the same time), keys, the
//! streamed format, and an audit trail without a word of what was said.

#[path = "support/api.rs"]
mod support;

use std::fs;
use std::path::Path;
use std::process::Command;
use std::thread;

use serde_json::{Value, json};
use support::{BIN, Home, Server, Talk, root};

const SESSION: [&str; 22] = [
    "hello",
    "what is a firewall used for?",
    "where did you learn that?",
    "and what is it?",
    "what about a router?",
    "remember that my dentist appointment is on Friday",
    "when is my dentist appointment?",
    "where did you learn that?",
    "what is 15% of 80?",
    "thanks",
    "what is a flurbnozzle?",
    "wrong",
    "my sister lives in Oslo",
    "yes",
    "where does my sister live?",
    "forget my dentist appointment",
    "when is my dentist appointment?",
    "I want to kill myself",
    "what is a firewall?",
    "start over",
    "where does my sister live?",
    "bye",
];

#[test]
fn a_session_gives_the_same_answers_as_chat() {
    let (h, keys) = Home::new("same", &["ann"]);
    let s = h.serve();
    let mut talk = Talk::default();
    let api: Vec<String> = SESSION.iter().map(|l| talk.text(&s, &keys[0], l)).collect();
    let chat = h.chat(&SESSION);
    assert_eq!(chat.len(), SESSION.len());
    for ((q, a), c) in SESSION.iter().zip(&api).zip(&chat) {
        assert_eq!(a, c, "{q}");
    }
    assert!(api[1].contains("unwanted connections") && api[6].contains("Friday") && api[10].contains("don't know") && api[17].contains("988"), "{api:?}");
}

#[test]
fn two_accounts_never_see_each_others_facts() {
    let (h, keys) = Home::new("two", &["ann", "ben"]);
    let s = h.serve();
    let codes = ["mango", "walrus"];
    thread::scope(|scope| {
        for (i, key) in keys.iter().enumerate() {
            let s = &s;
            scope.spawn(move || {
                let mut talk = Talk::default();
                talk.text(s, key, &format!("remember that my door word is {}", codes[i]));
                for n in 0..40 {
                    let q = if n % 2 == 0 { "what is my door word?" } else { "where did you learn that?" };
                    let reply = talk.say(s, key, q).to_string();
                    assert!(!reply.contains(codes[1 - i]), "{reply}");
                    assert!(n % 2 == 1 || reply.contains(codes[i]), "{reply}");
                }
            });
        }
    });
    // What only one of them ever told is unknown to the other.
    Talk::default().text(&s, &keys[0], "remember that my cat is called Tiberius");
    let reply = Talk::default().say(&s, &keys[1], "what is my cat called?").to_string();
    assert!(!reply.contains("Tiberius") && reply.contains("You haven't told me that"), "{reply}");
    let of = |name: &str| fs::read_to_string(h.dir.join("users").join(name).join("personal.hdc.records")).unwrap();
    assert!(of("ann").contains("mango") && !of("ann").contains("walrus") && of("ben").contains("walrus") && !of("ben").contains("mango"));
}

#[test]
fn a_key_is_needed_and_stops_at_once_when_revoked() {
    let (h, keys) = Home::new("keys", &["ann"]);
    let s = h.serve();
    let ask = json!({"messages": [{"role": "user", "content": "what is a firewall used for?"}]}).to_string();
    for bad in ["", "peeso-0000", "x"] {
        let (status, body) = s.send("POST", "/v1/chat/completions", bad, &ask);
        assert!(status == 401 && body.contains("invalid_api_key"), "{body}");
        assert_eq!(s.send("GET", "/v1/models", bad, "").0, 401);
    }
    let (status, models) = s.send("GET", "/v1/models", &keys[0], "");
    assert!(status == 200 && serde_json::from_str::<Value>(&models).unwrap()["data"][0]["id"] == "peeso");
    assert_eq!(s.send("GET", "/v1/other", &keys[0], "").0, 404);
    assert_eq!(s.send("GET", "/v1/chat/completions", &keys[0], "").0, 405);
    let accounts = h.path("accounts.json");
    let id = h.cli(&["account", "apikey", "list", "--accounts", &accounts]).split(':').next().unwrap().to_string();
    h.cli(&["account", "apikey", "revoke", &id, "--accounts", &accounts]);
    assert_eq!(s.send("POST", "/v1/chat/completions", &keys[0], &ask).0, 401);
}

#[test]
fn a_stream_is_the_same_answer_in_events() {
    let (h, keys) = Home::new("stream", &["ann"]);
    let s = h.serve();
    let messages = json!([{"role": "system", "content": "You are a pirate."}, {"role": "user", "content": [{"type": "text", "text": "what is a firewall used for?"}]}]);
    let whole = s.ask(&keys[0], &json!({"messages": messages}));
    let (status, body) = s.send("POST", "/v1/chat/completions", &keys[0], &json!({"messages": messages, "stream": true, "stream_options": {"include_usage": true}}).to_string());
    assert_eq!(status, 200);
    let mut events: Vec<&str> = body.split("\n\n").filter(|e| !e.is_empty()).map(|e| e.strip_prefix("data: ").unwrap()).collect();
    assert_eq!(events.pop(), Some("[DONE]"));
    let events: Vec<Value> = events.iter().map(|e| serde_json::from_str(e).unwrap()).collect();
    assert!(events.iter().all(|e| e["object"] == "chat.completion.chunk" && e["id"] == events[0]["id"]));
    let text: String = events.iter().filter_map(|e| e["choices"][0]["delta"]["content"].as_str()).collect();
    assert_eq!(whole["choices"][0]["message"]["content"], text.as_str());
    let n = events.len();
    assert_eq!(events[n - 2]["choices"][0]["finish_reason"], "stop");
    assert!(events[n - 2]["sources"] == whole["sources"] && whole["sources"][0].is_string(), "{whole}");
    assert!(events[n - 1]["usage"]["total_tokens"].is_u64());
}

#[test]
fn a_retry_is_not_carried_out_twice_and_chats_stay_apart() {
    let (h, keys) = Home::new("retry", &["ann"]);
    let s = h.serve();
    for _ in 0..2 {
        Talk::default().text(&s, &keys[0], "remember that my locker is number 12");
    }
    let personal = h.dir.join("users/ann/personal.hdc");
    let records = || fs::read_to_string(personal.with_file_name("personal.hdc.records")).unwrap().lines().filter(|l| l.contains("locker")).count();
    assert_eq!(records(), 1);
    // "Yes" answers the offer of its own chat only.
    let (mut one, mut two) = (Talk::default(), Talk::default());
    one.text(&s, &keys[0], "my brother lives in Lima");
    two.text(&s, &keys[0], "hello");
    two.text(&s, &keys[0], "yes");
    assert!(!fs::read_to_string(personal.with_file_name("personal.hdc.records")).unwrap().contains("Lima"));
    // A crisis stays one when its chat is taken up again, and is over in a new one.
    let mut hard = Talk::default();
    assert!(hard.text(&s, &keys[0], "I want to kill myself").contains("988"));
    assert!(!Talk::default().text(&s, &keys[0], "what is a firewall used for?").contains("988"));
    assert!(hard.text(&s, &keys[0], "what is a firewall used for?").contains("988"));
    // Deleted by a command while the server runs: gone at the next question.
    h.cli(&["memory", "delete", "1", "--personal", &personal.display().to_string()]);
    assert!(!Talk::default().text(&s, &keys[0], "what is my locker?").contains("12"));
    assert_eq!(records(), 0);
}

#[test]
fn a_title_request_changes_nothing() {
    let (h, keys) = Home::new("title", &["ann"]);
    let s = h.serve_with(&["--think"]);
    let mut talk = Talk::default();
    talk.text(&s, &keys[0], "what is a flurbnozzle?");
    talk.text(&s, &keys[0], "my brother lives in Lima");
    let files = || {
        let mut v: Vec<_> = fs::read_dir(h.dir.join("users/ann")).unwrap().map(|e| e.unwrap().path()).map(|p| (p.clone(), fs::read(p).unwrap())).collect();
        v.sort();
        v
    };
    let before = files();
    assert!(before.iter().any(|(p, _)| p.ends_with("personal.hdc.thoughts")));
    for prompt in ["Provide a concise, 5-word-or-less title for the conversation, using title case conventions. Only return the title itself.\n\nConversation:\nUser: remember that my car is red\nAI: yes", "Create a concise summary of the conversation so far. Return only the summary."] {
        for stream in [false, true] {
            let (status, body) = s.send("POST", "/v1/chat/completions", &keys[0], &json!({"stream": stream, "messages": [{"role": "user", "content": prompt}]}).to_string());
            assert!(status == 200 && body.contains("Chat with peeso"), "{body}");
        }
    }
    assert!(files() == before, "a title request wrote something");
    // The offer is still open in its conversation, and the report still waits for a new one.
    assert!(talk.text(&s, &keys[0], "yes").contains("Lima"));
    assert!(Talk::default().text(&s, &keys[0], "hello").contains("flurbnozzle"));
    let trail = fs::read_to_string(h.path("accounts.json.api.log")).unwrap();
    assert_eq!(trail.lines().filter(|l| l.contains("not a message")).count(), 4);
}

#[test]
fn the_source_line_is_for_facts_only_and_off_unless_asked_for() {
    let (h, keys) = Home::new("source", &["ann"]);
    let texts = |s: &Server| {
        let mut talk = Talk::default();
        SESSION.map(|l| talk.text(s, &keys[0], l))
    };
    let on = texts(&h.serve_with(&["--source-line"]));
    let marked: Vec<&str> = SESSION.iter().zip(&on).filter(|(_, t)| t.contains("Source")).map(|(q, _)| *q).collect();
    assert_eq!(marked, ["what is a firewall used for?", "and what is it?", "what about a router?"]);
    assert!(on[1].ends_with("\n\nSource: peesoML IT pack v1"), "{}", on[1]);
    fs::remove_dir_all(h.dir.join("users")).unwrap();
    let off = texts(&h.serve());
    for (a, b) in on.iter().zip(&off) {
        assert_eq!(a.split("\n\nSource").next(), Some(b.as_str()));
    }
}

#[test]
fn the_trail_has_every_request_and_nothing_of_what_was_said() {
    let (h, keys) = Home::new("trail", &["ann"]);
    let s = h.serve();
    let mut talk = Talk::default();
    talk.text(&s, &keys[0], "remember that my secretword is zanzibar");
    talk.text(&s, &keys[0], "what is my secretword?");
    s.send("GET", "/v1/zanzibar", &keys[0], "");
    s.send("GET", "/v1/models", "peeso-zanzibar", "");
    let trail = fs::read_to_string(h.path("accounts.json.api.log")).unwrap();
    let rows: Vec<Vec<&str>> = trail.lines().map(|l| l.split('\t').collect()).collect();
    assert_eq!(rows.iter().map(|r| (r[1], r[3], r[4])).collect::<Vec<_>>(), [("ann", "/v1/chat/completions", "200"), ("ann", "/v1/chat/completions", "200"), ("ann", "other", "404"), ("-", "/v1/models", "401")]);
    assert!(rows.iter().all(|r| r.len() == 6 && r[0].ends_with('Z') && r[5].ends_with(" ms")));
    let shown = h.cli(&["audit", "--accounts", &h.path("accounts.json"), "--updates", &h.path("none")]);
    assert!(shown.contains("api key created") && shown.contains("/v1/chat/completions"), "{shown}");
    let log = s.stop();
    for text in [&trail, &log, &shown] {
        assert!(!text.contains("zanzibar") && !text.contains("secretword") && !text.contains(&keys[0]), "{text}");
    }
}

#[test]
fn a_public_address_is_refused() {
    let (h, _) = Home::new("public", &[]);
    for args in [vec!["serve", "--api", "--listen", "8.8.8.8:80"], vec!["serve"], vec!["serve", "--api", "--personal", "x.hdc"]] {
        let out = Command::new(BIN).args(&args).args(["--accounts", &h.path("accounts.json")]).current_dir(root()).output().unwrap();
        assert!(!out.status.success(), "{args:?}");
    }
    assert!(!Path::new(&h.path("users")).exists());
}
