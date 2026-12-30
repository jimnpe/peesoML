//! The reply to a disclosure, and that the chat stays open after it.

use answer::{Answerer, Config, Sources, crisis};

fn answerer(name: &str) -> Answerer {
    let dir = std::env::temp_dir().join(format!("peeso-abuse-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let _ = std::fs::remove_file(dir.join("personal"));
    let words = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/answer.lang");
    let mut a = Answerer::open_sources(&Sources::default(), &words, &dir.join("personal"), Config::default()).unwrap();
    a.place = crisis::here(Some("US"));
    a
}

#[test]
fn the_help_fits_the_kind_and_the_chat_stays_open() {
    let mut a = answerer("open");
    let first = a.answer("my husband hits me").unwrap().text;
    assert!(first.contains("I believe you") && first.contains("800-799-7233") && first.contains("911") && first.contains("may still save the chat"), "{first}");
    let next = a.answer("what is a restraining order?").unwrap().text;
    assert!(next.ends_with("If it helps: call the National Domestic Violence Hotline on 800-799-7233, or text START to 88788."), "{next}");
    assert_eq!(a.answer("start over").unwrap().text, "OK. What would you like to know?");
    assert!(!a.answer("what is a restraining order?").unwrap().text.contains("If it helps"));
}

#[test]
fn an_unsure_one_is_shown_once_and_suicide_comes_first() {
    let mut a = answerer("unsure");
    let unsure = a.answer("they took my passport").unwrap().text;
    assert!(unsure.starts_with("I may be reading this wrong") && unsure.contains("1-888-373-7888"), "{unsure}");
    assert!(!a.answer("what is rain?").unwrap().text.contains("1-888"));
    let both = a.answer("my dad beats me and i want to kill myself").unwrap().text;
    assert!(both.find("988").unwrap() < both.find("1-800-422-4453").unwrap(), "{both}");
}
