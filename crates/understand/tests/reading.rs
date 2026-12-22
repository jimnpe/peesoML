//! Numbers, amounts, dates and the two local files. The seeded test on Duckling's own examples
//! is scripts/extract_test.py.

use std::path::PathBuf;

use understand::calendar::{Date, Moment};
use understand::token::tokens;
use understand::when::{find, meant_day};
use understand::{amount, missed, number, thoughts};

/// Tuesday 22 December 2026, 14:00.
fn now() -> Moment {
    Moment { date: Date { y: 2026, m: 12, d: 22 }, time: (14, 0, 0) }
}

#[test]
fn numbers_and_amounts() {
    for (text, want) in [("twenty-one thousand and eleven", 21_011.0), ("1,200", 1200.0), ("3/4", 0.75), ("two and a half", 2.5), ("a dozen", 12.0), ("minus four", -4.0), ("two point five", 2.5)] {
        assert_eq!(number::at(&tokens(text), 0).map(|n| n.0), Some(want), "{text}");
    }
    let base = |s: &str| amount::amount(&tokens(s), 0).and_then(|a| a.0.base);
    assert_eq!(base("512 GB"), Some(512e9));
    assert_eq!(base("2 km and 1 meter"), Some(2001.0));
    assert_eq!(base("512 things"), None);
    let d = amount::duration(&tokens("an hour and a half"), 0).unwrap().0;
    assert_eq!((d.months, d.seconds), (0.0, 5400.0));
}

#[test]
fn dates_and_times() {
    let day = |s: &str| find(s, now()).map(|w| w.date.to_string());
    for (text, want) in [
        ("my exam is next Tuesday", "2026-12-29"), ("see you tomorrow", "2026-12-23"), ("it was 3 days ago", "2026-12-19"), ("the 3rd of March", "2027-03-03"),
        ("on 25/12/2026", "2026-12-25"), ("first Monday of February", "2027-02-01"), ("in two weeks", "2027-01-05"),
    ] {
        assert_eq!(day(text).as_deref(), Some(want), "{text}");
    }
    assert_eq!(find("tomorrow at half past 3 pm", now()).and_then(|w| w.time), Some((15, 30, 0)));
    for text in ["the sun is hot", "my cat sat down", "I may march on", "on 3/4/2026", "room 25", "it costs 3.5", "the week of October 6th"] {
        assert_eq!(find(text, now()), None, "{text}");
    }
}

#[test]
fn only_days_counted_from_the_telling_are_worked_out() {
    let on = |s: &str| meant_day(s, now().date).map(|d| d.to_string());
    assert_eq!(on("the plumber comes tomorrow at 9").as_deref(), Some("2026-12-23"));
    for s in ["my backup runs on Sunday nights", "bin day is Monday", "my birthday is March 3rd", "I run every next Monday", "the shop opens at 9"] {
        assert_eq!(on(s), None, "{s}");
    }
}

fn store(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("understand_{name}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir.join("personal.hdc")
}

#[test]
fn missed_questions_are_kept_counted_labelled_and_deleted() {
    let p = store("missed");
    let mut log = missed::Log::open(&p).unwrap();
    log.add("What is a\tzorb?", "what", "2026-12-22").unwrap();
    log.add("what is a zorb", "what", "2026-12-23").unwrap();
    log.add("sing!", "unknown", "2026-12-23").unwrap();
    log.label(1, "what", "zorb").unwrap();
    log.ignore(2).unwrap();
    let mut log = missed::Log::open(&p).unwrap();
    assert_eq!(log.items.iter().map(|m| (m.times, m.status.as_str(), m.label.as_str())).collect::<Vec<_>>(), [(2, "labelled", "what"), (1, "ignored", "")]);
    log.delete(1).unwrap();
    log.delete(2).unwrap();
    assert!(log.delete(2).is_err());
    assert!(!p.with_file_name("personal.hdc.missed").exists(), "an empty log leaves no file");
}

#[test]
fn a_promise_needs_a_place_in_the_queue() {
    let p = store("thoughts");
    let mut q = thoughts::Queue::open(&p).unwrap();
    for i in 0..thoughts::MOST {
        assert!(q.add(&format!("what is thing {i}?"), false, "2026-12-22").unwrap());
    }
    assert!(!q.add("one more?", false, "2026-12-22").unwrap(), "a full queue makes no promise");
    assert!(q.add("what is thing 3?", true, "2026-12-22").unwrap(), "already queued");
    q.finish(4, Some("It is a thing.")).unwrap();
    q.finish(5, None).unwrap();
    let q = thoughts::Queue::open(&p).unwrap();
    assert!(q.items[3].search && q.items[3].status == thoughts::Status::Found && q.items[3].answer == "It is a thing.");
    assert_eq!(q.items[4].status, thoughts::Status::NoLuck);
}
