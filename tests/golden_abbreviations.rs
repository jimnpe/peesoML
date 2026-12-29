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
        page("WZv6", "Proper noun", &["{{lb|en|Internet}} Version 6 of the Wug Zorb."]),
        page("QNS", "Proper noun", &["{{initialism of|en|Quiet Night Society}}", "{{lb|en|Internet}} {{initialism of|en|Quick Name System}}"]),
        page("ZU", "Proper noun", &["{{initialism of|en|Zorbian Union}}"]),
        page("XQ", "Noun", &["{{lb|en|Internet}} {{initialism of|en|wug pornography}}"]),
        page("zu", "Noun", &["A small wug."]),
        page("WZB", "Proper noun", &["{{lb|en|computing}} {{initialism of|en|Wug Zorb Bus}} {{gloss|a way to join wugs}}"]),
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

    // Several meanings: never one as the only one, the computing one first, and one is picked.
    let mut b = open("p2.hdc");
    assert_eq!(say(&mut b, "what is qns?"), "QNS can stand for Quick Name System (computing) or Quiet Night Society.");
    assert_eq!(say(&mut b, "the computing one"), "QNS stands for Quick Name System.");
    assert_eq!(say(&mut b, "the second one?"), "QNS stands for Quiet Night Society.");
    assert_eq!(say(&mut b, "what else can it mean?"), "Those are all the meanings of “QNS” I have.");

    // A word stays the word unless it is written the abbreviation's way.
    let mut c = open("p3.hdc");
    assert_eq!(say(&mut c, "what does zu mean?"), "“zu” means: a small wug.");
    assert_eq!(say(&mut c, "what does ZU mean?"), "I know ZU as Zorbian Union, but not in computing.");
    assert_eq!(c.answer("what does ZU mean?").unwrap().tier, Tier::DontKnow);
    assert_eq!(say(&mut c, "what is wzb?"), "WZB stands for Wug Zorb Bus, a way to join wugs.");
    // What a sexual abuse or pornography term stands for is never volunteered.
    assert_eq!(c.answer("what is XQ?").unwrap().tier, Tier::DontKnow);
    assert!(!say(&mut c, "what does XQ mean?").contains("porn"));
    // "IT" in capitals is not the thing just talked about.
    assert!(!say(&mut c, "what is IT?").to_lowercase().contains("wug"));
    assert_eq!(c.answer("what is a zorbwug?").unwrap().tier, Tier::DontKnow);
    // Wikipedia's list comes first among the computing meanings, and both sources are credited.
    let list = root.join("list.dict");
    fs::write(&list, to_text("Test list (CC BY-SA 4.0)", &[], dictionary::list::read("* [[Wug Net|QNS]]—Wug Net Service\n"))).unwrap();
    let both = Sources { dictionaries: vec![list, dict.clone()], ..Sources::default() };
    let mut d = Answerer::open_sources(&both, &templates, &root.join("p5.hdc"), Config::default()).unwrap();
    assert_eq!(say(&mut d, "what is qns?"), "QNS can stand for Wug Net Service (computing), Quick Name System (computing), or Quiet Night Society.");
    assert_eq!(say(&mut d, "where did you learn that?"), "That came from Test Wiktionary (CC BY-SA 4.0) and Test list (CC BY-SA 4.0).");
    // The first dictionary with the word is used, but a word written in capitals that it only
    // has as a word is looked for in the next.
    let plain = root.join("first.dict");
    let words = "#credit\tTest WordNet (CC0 1.0)\novl\tnoun\t0\ta flat round wug\nraz\tnoun\t0\ta quick wug\nZED\tnoun\t0\ta club of wugs\n";
    fs::write(&plain, words).unwrap();
    let second = root.join("second.dict");
    let second_dump = [page("RAZ", "Proper noun", &["{{initialism of|en|Row of Allied Zorbs}}"]), page("zed", "Verb", &["To wug."])].concat();
    let raz = wiktionary::read(second_dump.as_bytes(), &LabelMap::parse("").unwrap()).unwrap();
    fs::write(&second, to_text("Test Wiktionary (CC BY-SA 4.0)", &[dictionary::FORMAT], raz)).unwrap();
    // A pack's answer about an abbreviation is written with its capitals too.
    let pack = root.join("facts.txt");
    fs::write(&pack, "# Test pack v1: two facts\n\nwzcp | IsA | zorb system\nwzcp | UsedFor | joining zorbs\n").unwrap();
    let image = root.join("pack.hdc");
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_peeso-cli")).args(["compile-pack", "--pack"]).arg(&pack).arg("--out").arg(&image).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let sources = Sources { dictionaries: vec![plain, second, dict.clone()], packs: vec![image], ..Sources::default() };
    let mut d = Answerer::open_sources(&sources, &templates, &root.join("p4.hdc"), Config::default()).unwrap();
    assert_eq!(say(&mut d, "what does raz mean?"), "“raz” means: a quick wug.");
    assert_eq!(say(&mut d, "what does RAZ mean?"), "I know RAZ as Row of Allied Zorbs, but not in computing.");
    assert_eq!(say(&mut d, "what is wzcp used for?"), "WZCP is used for joining zorbs.");
    // What it stands for says what it is, before a pack's one line about it.
    assert!(say(&mut d, "what is wzcp?").starts_with("WZCP stands for Wug Zorb"));
    // Nothing but "the" is asked: no name, and no crash.
    assert_eq!(d.answer("what is the?").unwrap().tier, Tier::DontKnow);
    // Capitals are not answered with an ordinary word, unless nothing else is known.
    assert_eq!(say(&mut d, "what is OVL?"), "I only know “OVL” as a word: a flat round wug.");
    assert_eq!(d.answer("what is OVL?").unwrap().tier, Tier::DontKnow);
    // No letter is cut off a word in capitals or with a digit, and no other word is put in.
    for q in ["what is RAZS?", "what is WZCPS2?", "what is RRRAZ?"] {
        assert_eq!(d.answer(q).unwrap().tier, Tier::DontKnow, "{q}");
        assert!(!say(&mut d, q).contains("Row of Allied"), "{q}");
    }
    // An ordinary word stays as typed, also where the dictionary's own entry has capitals.
    assert_eq!(say(&mut d, "what does zed mean?"), "“zed” means: a club of wugs.");
    fs::remove_dir_all(&root).unwrap();
}
