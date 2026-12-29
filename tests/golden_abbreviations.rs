//! Abbreviations from a Wiktionary dump: said as what they stand for, with their capitals, the
//! computing one first when the chat is about computers, and ordinary words left as they were.

use std::fs;
use std::path::Path;

use answer::{Answerer, Config, Sources, Tier};
use dictionary::{to_text, wiktionary};
use fairness::labels::LabelMap;

fn page(title: &str, pos: &str, lines: &[&str]) -> String {
    let lines: String = lines.iter().map(|l| format!("# {l}\n")).collect();
    format!("<page>\n<title>{title}</title>\n<ns>0</ns>\n<text>==English==\n==={pos}===\n{lines}</text>\n</page>\n")
}

#[test]
fn an_abbreviation_is_said_as_what_it_stands_for() {
    let root = std::env::temp_dir().join(format!("peesoml_golden_abbreviations_{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();
    let dump = [
        page("WZCP", "Proper noun", &["{{lb|en|networking}} {{initialism of|en|[[wug|Wug]] Zorb Configuration Protocol}}"]),
        page("Wug Zorb Configuration Protocol", "Proper noun", &["A [[protocol]] that hands out addresses."]),
        page("WZv6", "Proper noun", &["Version 6 of the Wug Zorb."]),
        page("QNS", "Proper noun", &["{{initialism of|en|Quiet Night Society}}", "{{lb|en|Internet}} {{initialism of|en|Quick Name System}}"]),
        page("ZU", "Proper noun", &["{{initialism of|en|Zorbian Union}}"]),
        page("zu", "Noun", &["A small wug."]),
        page("WZB", "Proper noun", &["{{initialism of|en|Wug Zorb Bus}} {{gloss|a way to join wugs}}"]),
        page("wzb", "Noun", &["A WZB stick."]),
    ]
    .concat();
    let senses = wiktionary::read(dump.as_bytes(), &LabelMap::parse("").unwrap()).unwrap();
    let dict = root.join("wiktionary.dict");
    fs::write(&dict, to_text("Test Wiktionary (CC BY-SA 4.0)", &[dictionary::FORMAT], senses)).unwrap();
    let templates = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/answer.lang");
    let open = |p: &str| Answerer::open_sources(&Sources { dictionaries: vec![dict.clone()], ..Sources::default() }, &templates, &root.join(p), Config::default()).unwrap();
    let say = |a: &mut Answerer, q: &str| a.answer(q).unwrap().text;

    let mut a = open("p1.hdc");
    let long = "WZCP stands for Wug Zorb Configuration Protocol, a protocol that hands out addresses.";
    assert_eq!(say(&mut a, "what is wzcp?"), long);
    assert_eq!(say(&mut a, "where did you learn that?"), "That came from Test Wiktionary (CC BY-SA 4.0).");
    assert_eq!(say(&mut a, "What does WZCP mean?"), long);
    assert_eq!(say(&mut a, "what is wzv6?"), "“WZv6” means: Version 6 of the Wug Zorb.");

    // Not talking about computers: the dictionary's first, and that there are more.
    let mut b = open("p2.hdc");
    assert_eq!(say(&mut b, "what is qns?"), "QNS stands for Quiet Night Society. It can stand for other things too; ask what else it can mean.");
    assert!(say(&mut b, "what else can it mean?").contains("Quick Name System"));
    // After a question about a network protocol the computing one is first.
    assert_eq!(say(&mut a, "what is wzcp?"), long);
    assert_eq!(say(&mut a, "what is qns?"), "QNS stands for Quick Name System. It can stand for other things too; ask what else it can mean.");

    // A word stays the word unless it is written the abbreviation's way.
    let mut c = open("p3.hdc");
    assert_eq!(say(&mut c, "what does zu mean?"), "“zu” means: a small wug.");
    assert_eq!(say(&mut c, "what does ZU mean?"), "ZU stands for Zorbian Union.");
    assert_eq!(say(&mut c, "what is wzb?"), "WZB stands for Wug Zorb Bus, a way to join wugs.");
    assert_eq!(c.answer("what is a zorbwug?").unwrap().tier, Tier::DontKnow);
    // The first dictionary with the word is used, but a word written in capitals that it only
    // has as a word is looked for in the next.
    let plain = root.join("first.dict");
    let words = "#credit\tTest WordNet (CC0 1.0)\nraz\tnoun\t0\ta quick wug\nZED\tnoun\t0\ta club of wugs\n";
    fs::write(&plain, words).unwrap();
    let second = root.join("second.dict");
    let second_dump = [page("RAZ", "Proper noun", &["{{initialism of|en|Row of Allied Zorbs}}"]), page("zed", "Verb", &["To wug."])].concat();
    let raz = wiktionary::read(second_dump.as_bytes(), &LabelMap::parse("").unwrap()).unwrap();
    fs::write(&second, to_text("Test Wiktionary (CC BY-SA 4.0)", &[dictionary::FORMAT], raz)).unwrap();
    // A pack's answer about an abbreviation is written with its capitals too.
    let pack = root.join("facts.txt");
    fs::write(&pack, "# Test pack v1: one fact\n\nwzcp | IsA | zorb system\n").unwrap();
    let image = root.join("pack.hdc");
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_peeso-cli")).args(["compile-pack", "--pack"]).arg(&pack).arg("--out").arg(&image).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let sources = Sources { dictionaries: vec![plain, second, dict.clone()], packs: vec![image], ..Sources::default() };
    let mut d = Answerer::open_sources(&sources, &templates, &root.join("p4.hdc"), Config::default()).unwrap();
    assert_eq!(say(&mut d, "what does raz mean?"), "“raz” means: a quick wug.");
    assert_eq!(say(&mut d, "what does RAZ mean?"), "RAZ stands for Row of Allied Zorbs.");
    assert_eq!(say(&mut d, "what is wzcp?"), "WZCP is a zorb system.");
    // Nothing but "the" is asked: no name, and no crash.
    assert_eq!(d.answer("what is the?").unwrap().tier, Tier::DontKnow);
    // An ordinary word stays as typed, also where the dictionary's own entry has capitals.
    assert_eq!(say(&mut d, "what does zed mean?"), "“zed” means: a club of wugs.");
    fs::remove_dir_all(&root).unwrap();
}
