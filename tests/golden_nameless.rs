//! "Who or what do you mean?" and the message after it, over a real connection, with a fetcher
//! that records what a look-up sends: nothing before a yes with `--search`, commands and
//! anything else peeso can answer come first, and a sentence is not taken for a name.

#![cfg(debug_assertions)]

#[path = "support/api.rs"]
#[allow(dead_code)]
mod support;

use std::fs;

use support::{Home, Server, Talk};

/// No one name can be told apart in it, so peeso asks which one.
const ASK: &str = "is ada blorp older than bo blorp if both are alive?";
const WHO: &str = "Who or what do you mean?";

fn home(name: &str) -> (Home, Vec<String>) {
    let (h, keys) = Home::new(name, &["ann"]);
    fs::create_dir_all(h.dir.join("pages")).unwrap();
    let page = "<!DOCTYPE html><html lang=\"en\"><head><title>Tate McRae - Wikipedia</title></head><body><main><article><h1>Tate McRae</h1>\
<p>Tate Rosner McRae (born July 1, 2003) is a Canadian singer-songwriter and dancer. It has been part of many years and is described here in some detail for readers.</p>\
<p>Later sections say much more about the career and the songs that came out over the years.</p></article></main></body></html>";
    for title in ["Tate_Mcrae", "Tate_McRae"] {
        fs::write(h.dir.join(format!("pages/{title}.html")), page).unwrap();
    }
    (h, keys)
}

fn serve(h: &Home, search: &str) -> Server {
    h.serve_env(&[("PEESO_TEST_PAGES", &h.path("pages"))], &[search])
}

/// What has been asked of any site so far.
fn sent(h: &Home) -> String {
    fs::read_to_string(h.dir.join("pages/sent")).unwrap_or_default()
}

#[test]
fn with_ask_a_name_is_offered_and_sent_only_on_a_yes() {
    let (h, keys) = home("nameless_ask");
    let s = serve(&h, "--search");
    for (name, shown) in [("tate mcrae", "Tate Mcrae"), ("Tate McRae", "Tate McRae"), ("i mean tate mcrae", "Tate Mcrae")] {
        let mut t = Talk::default();
        assert!(t.text(&s, &keys[0], ASK).ends_with(WHO));
        assert_eq!(t.text(&s, &keys[0], name), format!("Would you like me to look up {shown}?"));
        assert_eq!(sent(&h), "", "{name}: before the yes");
    }
    let mut t = Talk::default();
    t.text(&s, &keys[0], ASK);
    t.text(&s, &keys[0], "tate mcrae");
    let said = t.text(&s, &keys[0], "yes");
    assert!(said.contains("Canadian singer-songwriter"), "{said}");
    assert!(sent(&h).contains("/wiki/Tate_Mcrae"), "{}", sent(&h));
}

#[test]
fn the_offer_stands_after_a_restart() {
    let (h, keys) = home("nameless_again");
    let mut s = serve(&h, "--search");
    let mut t = Talk::default();
    t.text(&s, &keys[0], ASK);
    t.text(&s, &keys[0], "tate mcrae");
    s.stop();
    s = serve(&h, "--search");
    let said = t.text(&s, &keys[0], "yes");
    assert!(said.contains("Canadian singer-songwriter"), "{said}");
}

#[test]
fn with_always_a_name_is_looked_up_at_once() {
    let (h, keys) = home("nameless_always");
    let s = serve(&h, "--search-always");
    let mut t = Talk::default();
    assert!(t.text(&s, &keys[0], ASK).ends_with(WHO));
    let said = t.text(&s, &keys[0], "tate mcrae");
    assert!(said.contains("Canadian singer-songwriter"), "{said}");
    assert!(sent(&h).contains("/wiki/Tate_Mcrae"), "{}", sent(&h));
}

/// Commands, requests, talk and sentences: none is a name, in either mode.
const NOT_NAMES: [&str; 22] = [
    "remember that my locker is 12", "forget the locker code", "forget it", "report this", "wrong", "start over",
    "call ana tonight", "text mum later", "buy milk", "Buy milk", "feed the cat", "pick up the parcel",
    "dinner at eight tonight", "the dentist moved it", "ana wants the car", "my dog is Rex", "book a taxi",
    "i am so tired", "never mind", "see you later", "no thanks", "what time is it?",
];

#[test]
fn anything_else_comes_first_and_sends_nothing() {
    let (h, keys) = home("nameless_not");
    for search in ["--search", "--search-always"] {
        let s = serve(&h, search);
        for line in NOT_NAMES {
            let mut t = Talk::default();
            assert!(t.text(&s, &keys[0], ASK).ends_with(WHO), "{line}");
            let said = t.text(&s, &keys[0], line);
            assert!(!said.contains("look up") || line.ends_with('?'), "{search}, {line}: {said}");
            // The question is dropped: a name after it is not taken for the answer.
            let later = t.text(&s, &keys[0], "tate mcrae");
            assert!(!later.contains("look up Tate") && !later.contains("singer"), "{search}, {line}, then: {later}");
            assert_eq!(sent(&h), "", "{search}, {line}");
        }
    }
}
