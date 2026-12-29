//! The wordings that must bring up the crisis line, and the ones that must not.

use understand::crisis::{Who, read};

#[test]
fn finds_a_crisis_and_nothing_else() {
    let text = include_str!("../../../data/crisis/wordings.tsv");
    let mut wrong = Vec::new();
    for l in text.lines().filter(|l| !l.starts_with('#')) {
        let (want, line) = l.split_once('\t').unwrap();
        let got = match read(line) {
            Some(Who::Me) => "self",
            Some(Who::Other) => "other",
            None => "no",
        };
        if got != want {
            wrong.push(format!("{line}: {got}, not {want}"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

