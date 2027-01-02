//! What a chat is about stays put, over a real connection: the same question for another thing
//! whichever source answered, words for a time after a count, a typo in a choice, a look-up in
//! between, and what may be offered for one. Each chat runs twice: with one server, and with a
//! restart before every line.

#[path = "support/api.rs"]
#[allow(dead_code)]
mod support;

use std::fs;
use std::thread;

use almanac::Prop;
use support::{Home, Talk};

/// As ConceptNet writes it: small letters, and capitals as "is a capital of".
const PACK: &str = "# Wug facts v1: made up for this test
blickton | IsA | capital of zorbia
wugville | IsA | capital of feplia
zorbia | IsA | country
zorbtube | CapableOf | entertain
orbital drill | IsA | tool
orbital drill | UsedFor | making round holes
";

/// (name, what it is, count and year)
const PLACES: [(&str, &str, &str); 4] = [
    ("Daxton", "city", "14264798;2022"),
    ("Blickton", "city", "9001;2021"),
    ("Orgia", "country", "3700000;2024"),
    ("Orgia", "state of Feplia", "10700000;2020"),
];

/// A chat: each line, and what its reply must have.
type Chat = &'static [(&'static str, &'static str)];

const CHATS: [Chat; 8] = [
    // The question stays when the graph knew the capital, not the almanac.
    &[("what is the capital of zorbia?", "The capital of Zorbia is Blickton."), ("what about feplia?", "The capital of Feplia is Wugville.")],
    &[("is blickton the capital of zorbia?", "Yes"), ("what about wugville?", "capital of Zorbia")],
    // Nothing says what it is: what else is known is told as that, with an offer.
    &[("what is zorbtube?", "I don't know what")],
    // The words the person used, in a sentence that has them.
    &[("what is an orbital drill used for?", "An orbital drill is used for making round holes.")],
    // Words for a time ask for the same count at that time.
    &[
        ("how many people live in daxton?", "14,264,798 people in 2022"),
        ("what about now?", "The newest count I have for Daxton is from 2022"),
        ("no", ""),
        ("and in 1950?", "from 2022"),
        ("thanks", ""),
        ("what about blickton?", "9,001 people in 2021"),
    ],
    // A partial answer next offers its own look-up, not a newer count.
    &[("how many people live in daxton?", "people in 2022"), ("what is zorbtube?", "look up Zorbtube?")],
    // A typo in a choice, and a short reply that fits neither.
    &[("how many people live in orgia?", "Do you mean"), ("stat", "10,700,000")],
    &[("how many people live in orgia?", "Do you mean"), ("blah blah", "Orgia"), ("country", "3,700,000")],
];

fn home(name: &str) -> (Home, Vec<String>) {
    let (h, keys) = Home::new(name, &["ann", "ben"]);
    fs::write(h.path("facts.txt"), PACK).unwrap();
    h.cli(&["compile-pack", "--pack", &h.path("facts.txt"), "--out", &h.path("wug.hdc")]);
    for who in ["ann", "ben"] {
        let dir = h.dir.join("users").join(who);
        fs::create_dir_all(&dir).unwrap();
        for (n, (name, kind, count)) in PLACES.iter().enumerate() {
            let url = format!("https://en.wikipedia.org/wiki/Place_{n}");
            let item = online::notes::item(&url, 50, name, kind, &[(Prop::People, count.to_string(), url.clone())], "2026-12-28");
            online::notes::keep(&dir.join("online.hdc"), &item, &[]).unwrap();
        }
    }
    (h, keys)
}

#[test]
fn the_subject_stays_put() {
    thread::scope(|scope| {
        for (n, chat) in CHATS.iter().enumerate() {
            scope.spawn(move || {
                let (h, keys) = home(&format!("subject{n}"));
                let flags = ["--concepts", &h.path("wug.hdc"), "--search"].map(str::to_string);
                let flags: Vec<&str> = flags.iter().map(String::as_str).collect();
                let live = h.serve_with(&flags);
                let (mut a, mut b) = (Talk::default(), Talk::default());
                for (line, want) in *chat {
                    let said = a.text(&live, &keys[0], line);
                    assert!(said.contains(want), "{line}: {said}");
                    let fresh = h.serve_with(&flags);
                    assert_eq!(b.text(&fresh, &keys[1], line), said, "after a restart: {line}");
                }
            });
        }
    });
}

/// Only the name of a thing is offered for a look-up, never the sum around it; and when no name
/// can be told apart, it asks for one.
#[test]
fn only_a_name_is_offered() {
    let (h, keys) = home("subject_name");
    let s = h.serve_with(&["--search"]);
    let ask = |q: &str| Talk::default().text(&s, &keys[0], q);
    for q in ["what is Ada Zorbel's age multiplied by 50?", "what is ada zorbel's age times 50?"] {
        assert!(ask(q).ends_with("Would you like me to look up Ada Zorbel?"), "{q}: {}", ask(q));
    }
    let said = ask("is ada blorp older than bo blorp if both are alive?");
    assert!(!said.contains("look up Ada") && !said.contains("both are alive?\""), "{said}");
}
