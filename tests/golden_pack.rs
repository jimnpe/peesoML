//! A hand-written fact pack is compiled into its own image and answered with its credit (the
//! pack's name, file and line); the real IT pack compiles; without the pack, nothing changes.

use std::fs;
use std::process::Command;

use answer::{Answerer, Config, Sources};

#[test]
fn pack_facts_are_answered_with_their_credit() {
    let root = std::env::temp_dir().join("peesoml_golden_pack");
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();
    let pack = root.join("facts.txt");
    fs::write(&pack, "# Test pack v1: two facts\n\nfirewall | UsedFor | blocking unwanted connections\nfirewall | IsA | security system\n").unwrap();
    let image = root.join("pack.hdc");
    let bin = env!("CARGO_BIN_EXE_peeso-cli");
    let out = Command::new(bin).args(["compile-pack", "--pack"]).arg(&pack).arg("--out").arg(&image).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert!(fs::read_to_string(format!("{}.source", image.display())).unwrap().contains("dataset = Test pack v1"));

    let templates = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/answer.lang");
    let cfg = Config { plain: 1.0, ratio: 0.7, seed_match: 0.5, recall: 0.5, ..Config::default() };
    let with = Sources { packs: vec![image.clone()], ..Sources::default() };
    let mut a = Answerer::open_sources(&with, &templates, &root.join("p1.hdc"), cfg).unwrap();
    assert_eq!(a.answer("what is a firewall used for?").unwrap().text, "A firewall is used for blocking unwanted connections.");
    let credit = a.answer("where did you learn that?").unwrap().text;
    assert!(credit.contains("Test pack v1") && credit.contains("facts.txt line 3"), "{credit}");

    let mut b = Answerer::open_sources(&Sources::default(), &templates, &root.join("p2.hdc"), cfg).unwrap();
    assert_eq!(b.answer("what is a firewall used for?").unwrap().text, "I don't know.");

    // The shipped IT pack parses and compiles (every line is a typed fact).
    let it = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packs/it-basics");
    let out = Command::new(bin).args(["compile-pack", "--pack"]).arg(&it).arg("--out").arg(root.join("it.hdc")).output().unwrap();
    assert!(out.status.success() && String::from_utf8_lossy(&out.stdout).contains("268 facts"), "{}", String::from_utf8_lossy(&out.stderr));
}
