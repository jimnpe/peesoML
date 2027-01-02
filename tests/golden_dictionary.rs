//! The shipped dictionary is Open English WordNet with its credit; chat quotes it for "what does
//! X mean?" and for "what is X?", never for a word it doesn't have, and works without it.

use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

use answer::{Answerer, Config, Sources, Tier};

fn repo(path: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").join(path)
}

#[test]
fn definitions_are_quoted_with_their_credit() {
    let root = std::env::temp_dir().join("peesoml_golden_dictionary");
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();
    let mut text = String::new();
    flate2::read::GzDecoder::new(fs::File::open(repo("data/dictionary/english.dict.gz")).unwrap()).read_to_string(&mut text).unwrap();
    assert!(text.starts_with("#credit\tOpen English WordNet 2026 (CC BY 4.0)\n"));
    let rows: Vec<Vec<&str>> = text.lines().filter(|l| !l.starts_with('#')).map(|l| l.split('\t').collect()).collect();
    assert!(rows.len() > 150_000 && rows.iter().all(|r| r.len() == 4) && rows.iter().any(|r| r[0] == "indiana" && r[1] == "name") && rows.is_sorted_by(|a, b| a[0].to_lowercase() <= b[0].to_lowercase()));
    let dict = root.join("english.dict");
    fs::write(&dict, &text).unwrap();

    let open = |dictionaries: Vec<PathBuf>, p: &str| Answerer::open_sources(&Sources { dictionaries, ..Sources::default() }, &repo("data/answer.lang"), &root.join(p), Config::default()).unwrap();
    let mut a = open(vec![dict], "p1.hdc");
    let r = a.answer("What does ennui mean?").unwrap();
    assert_eq!((r.text.as_str(), r.tier), ("“ennui” means: the feeling of being bored by something tedious.", Tier::Plain));
    assert_eq!(a.answer("where did you learn that?").unwrap().text, "That came from Open English WordNet 2026 (CC BY 4.0).");
    assert!(a.answer("What is a PIN?").unwrap().text.contains("to gain access"), "written with its capitals");
    assert!(a.answer("what are polygons?").unwrap().text.contains("closed plane figure"));
    // One sense; the others when asked, each once.
    assert_eq!(a.answer("What does ennui mean?").unwrap().facts.len(), 1);
    assert_eq!(a.answer("what else can it mean?").unwrap().text, "That's the only meaning of “ennui” I have.");
    assert!(a.answer("what is a levee?").unwrap().text.starts_with("“levee” means: "));
    let more = a.answer("any other meanings?").unwrap();
    assert!(more.text.starts_with("“levee” can also mean: ") && more.facts.len() == 2, "{}", more.text);
    assert_eq!(a.answer("what else can it mean?").unwrap().text, "Those are all the meanings of “levee” I have.");
    // Definitions of peoples: judgements cut, dated wording named.
    let paths = fairness::Paths { groups: repo("data/fairness/groups.tsv"), relations: repo("data/fairness/stereotype-relations.tsv"), usage: Some(repo("data/fairness/usage.tsv.gz")), reviewed: root.join("reviewed.tsv") };
    a.knowledge.fairness = Some(fairness::Check::open(&paths, &root.join("p1.hdc")).unwrap());
    let people = a.answer("what is an Iroquois?").unwrap().text;
    assert!(!people.contains("warlike") && people.contains("today it's usually “Native American”") && people.contains("I left out a part"), "{people}");
    assert!(a.answer("what is an Eskimo?").unwrap().text.contains("today it's usually “Inuit or Yupik”"));
    a.reset_topics();
    assert_eq!(a.answer("what is a Canadian?").unwrap().text, "“Canadian” means: a native or inhabitant of Canada.");
    for q in ["what does blicketing mean?", "what is a zorbwug?"] {
        assert_eq!(a.answer(q).unwrap().tier, Tier::DontKnow, "{q}");
    }
    let mut without = open(Vec::new(), "p2.hdc");
    assert_eq!(without.answer("What does ennui mean?").unwrap().tier, Tier::DontKnow);
    fs::remove_dir_all(&root).unwrap();
}
