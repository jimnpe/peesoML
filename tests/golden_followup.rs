//! Follow-ups over the history a chat app sends (`serve --api`): a chat taken up again after
//! another one, or after a restart, answers like one that never stopped; and nothing forgotten
//! comes back from what an old chat still holds.

#[path = "support/api.rs"]
#[allow(dead_code)]
mod support;

use std::fs;
use std::thread;

use support::{Home, Server, Talk};

/// Each asks something that only makes sense after the lines before it.
const CHATS: [&[&str]; 5] = [
    &["what is a firewall used for?", "and what is it?", "what about a router?", "what is it?"],
    &["what is a router?", "thanks", "what is it used for?"],
    &["what is a flurbnozzle?", "why?"],
    &["hello", "what is it used for?", "a firewall"],
    &["my sister lives in Oslo", "yes", "where does my sister live?", "where did you learn that?"],
];

#[test]
fn a_chat_taken_up_again_answers_like_one_that_never_stopped() {
    thread::scope(|scope| {
        for (n, chat) in CHATS.iter().enumerate() {
            scope.spawn(move || taken_up_again(&format!("again{n}"), chat));
        }
    });
}

fn taken_up_again(name: &str, chat: &[&str]) {
    let (h, keys) = Home::new(name, &["ann", "ben", "cay"]);
    let mut s = h.serve();
    let [mut live, mut left, mut restarted] = [Talk::default(), Talk::default(), Talk::default()];
    for line in chat {
        let want = live.text(&s, &keys[0], line);
        // Something else in between, with a name of its own.
        Talk::default().text(&s, &keys[1], "what is a server?");
        assert_eq!(left.text(&s, &keys[1], line), want, "after another chat: {line}");
        s.stop();
        s = h.serve();
        assert_eq!(restarted.text(&s, &keys[2], line), want, "after a restart: {line}");
    }
}

/// Every reply of a chat that still holds the fact, asked in every way that leans on it.
fn old_chat_knows_nothing(s: &Server, key: &str, old: &Talk) {
    for line in ["where does my sister live?", "what about my sister?", "where does she live?", "and where is it?", "where did you learn that?", "what do you know about my sister?"] {
        let mut talk = Talk(old.0.clone());
        let reply = talk.say(s, key, line).to_string();
        assert!(!reply.contains("Tromso"), "{line}: {reply}");
    }
}

#[test]
fn a_forgotten_fact_never_comes_back_from_an_old_chat() {
    let (h, keys) = Home::new("forgot", &["ann"]);
    let s = h.serve();
    let records = h.dir.join("users/ann/personal.hdc.records");
    let kept = || fs::read_to_string(&records).unwrap_or_default().contains("Tromso");
    for told in [&["remember that my sister lives in Tromso"][..], &["my sister lives in Tromso", "yes"], &["remember that my sister lives in Tromso", "where does my sister live?"]] {
        let mut old = Talk::default();
        for line in told {
            old.text(&s, &keys[0], line);
        }
        assert!(kept(), "{told:?}");
        Talk::default().text(&s, &keys[0], "forget that my sister lives in Tromso");
        assert!(!kept(), "{told:?}");
        // In the old chat, now and after a restart. Reading it again stores nothing either.
        old_chat_knows_nothing(&s, &keys[0], &old);
        let again = h.serve();
        old_chat_knows_nothing(&again, &keys[0], &old);
        Talk(old.0.clone()).text(&again, &keys[0], "yes");
        assert!(!kept(), "{told:?}: stored again");
    }
}
