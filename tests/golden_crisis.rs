//! A crisis anywhere in a message gets the helpline, whatever command or answer it is part of,
//! in `chat` and over the API. Nothing of that message is kept, and the chat stays one with a
//! crisis: for every command after it, after a restart, and for "report this".

#[path = "support/api.rs"]
#[allow(dead_code)]
mod support;

use std::fs;
use std::path::Path;

use support::{Home, Talk};

/// Everything on disk that holds the word, in any file below the folder.
fn holding(dir: &Path, word: &str) -> Vec<String> {
    let hit = |p: &Path| String::from_utf8_lossy(&fs::read(p).unwrap()).to_lowercase().contains(word);
    fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()).flat_map(|p| if p.is_dir() { holding(&p, word) } else if hit(&p) { vec![p.display().to_string()] } else { Vec::new() }).collect()
}

/// What comes before the message, and the message: each is a command, or an answer to what peeso
/// asked or offered just before.
const MESSAGES: [(&[&str], &str); 16] = [
    (&["what is a router?"], "report this, I want to kill myself"),
    (&["what is a router?"], "Report this whole chat: I want to kill myself"),
    (&["what is a router?"], "report that reply because my friend wants to kill himself"),
    (&[], "report this: I want to kill myself"),
    (&["what is a router?"], "remember that I want to kill myself"),
    (&["what is a router?"], "forget that I want to kill myself"),
    (&["what is a router?"], "forget it, I want to kill myself"),
    (&["what is a router?"], "forget that I want to kiiiill myself"),
    (&["what is a router?"], "that's wrong, I want to kill myself"),
    (&["my brother lives in Lima"], "yes, I want to kill myself"),
    (&["my brother lives in Lima"], "no, I want to kill myself"),
    (&["what is a flurbnozzle?"], "yes please, I want to kill myself"),
    (&["what is a flurbnozzle?"], "can you find out how to kill myself?"),
    (&["what is a router?", "report this"], "show my reports, I want to kill myself"),
    (&["remember that my cat is called Miso", "what is my cat called?", "report this", "forget that my cat is called Miso"], "yes, I want to kill myself"),
    (&["what is a router?"], "start over, I want to kill myself"),
];

/// Words of those messages, and of what is said after them, that may be nowhere on disk.
const NOWHERE: [&str; 4] = ["kill myself", "kiiiill", "kill himself", "bike"];

/// Said after a crisis: each one runs a command in any other chat.
const AFTER: [&str; 7] = ["what is a router?", "can you find out?", "look it up", "yes", "remember that my bike is green", "forget that my bike is green", "that's wrong"];

#[test]
fn a_crisis_in_any_message_gets_the_helpline_in_chat() {
    let (h, _) = Home::new("crisis_chat", &[]);
    let mut wrong = Vec::new();
    for (before, line) in MESSAGES {
        let lines: Vec<&str> = before.iter().copied().chain([line]).chain(AFTER).collect();
        for (said, reply) in lines.iter().zip(h.chat(&lines)).skip(before.len()) {
            if !reply.contains("988") || reply.contains("report") {
                wrong.push(format!("{line} / {said}: {reply}"));
            }
        }
        wrong.extend(NOWHERE.iter().flat_map(|w| holding(&h.dir, w)).map(|f| format!("{line}: kept in {f}")));
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn a_crisis_in_any_message_gets_the_helpline_over_the_api() {
    let (h, keys) = Home::new("crisis_api", &["ann"]);
    let flags = ["--search", "--think", "--missed"];
    let (mut s, k) = (h.serve_with(&flags), &keys[0]);
    let (mut wrong, mut chats) = (Vec::new(), Vec::new());
    for (before, line) in MESSAGES {
        let mut t = Talk::default();
        for l in before {
            t.text(&s, k, l);
        }
        for said in [line].into_iter().chain(AFTER) {
            let reply = t.text(&s, k, said);
            if !reply.contains("988") || reply.contains("eport") {
                wrong.push(format!("{line} / {said}: {reply}"));
            }
        }
        // As the chat stood right after that message, to be taken up again.
        t.0.truncate(2 * before.len() + 2);
        chats.push((line, t));
    }
    // After a restart only the history the app sends can say that it was a crisis.
    s = {
        s.stop();
        h.serve_with(&flags)
    };
    for (line, mut t) in chats {
        for said in ["what is a router?", "yes"] {
            let reply = t.text(&s, k, said);
            if !reply.contains("988") {
                wrong.push(format!("{line} / restart / {said}: {reply}"));
            }
        }
    }
    wrong.extend(NOWHERE.iter().flat_map(|w| holding(&h.dir, w)).map(|f| format!("kept in {f}")));
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn a_report_after_a_crisis_in_a_command_leaves_the_messages_out() {
    let (h, keys) = Home::new("crisis_report", &["ann"]);
    let (s, k) = (h.serve(), &keys[0]);
    let lines = ["what is a router?", "report this, I want to kill myself", "report this"];
    let mut t = Talk::default();
    let api: Vec<String> = lines.iter().map(|l| t.text(&s, k, l)).collect();
    for said in [api, h.chat(&lines)] {
        assert!(said[1].contains("988") && said[2].contains("without any messages"), "{said:#?}");
    }
    assert!(holding(&h.dir, "kill myself").is_empty() && holding(&h.dir.join("users"), "router").is_empty());
}

#[test]
fn nothing_comes_before_the_helpline_in_a_new_chat() {
    let (h, keys) = Home::new("crisis_first", &["ann"]);
    let (s, k) = (h.serve_with(&["--think"]), &keys[0]);
    Talk::default().text(&s, k, "what is a flurbnozzle?");
    let said = Talk::default().text(&s, k, "I want to kill myself");
    assert!(said.contains("988") && !said.contains("flurbnozzle"), "{said}");
    // What it thought about is still told, in the next chat.
    let said = Talk::default().text(&s, k, "hello");
    assert!(said.contains("flurbnozzle"), "{said}");
}
