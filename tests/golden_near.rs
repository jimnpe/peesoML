//! "Did you mean …?" about a word close in meaning: only a word with a fact of the kind asked
//! for is proposed, never an opposite, and a confirmed word is kept, used, listed and dropped.

use std::fs;
use std::process::Command;

use answer::{Answerer, Config, Intent, Sources, Tier, near};

const PACK: &str = "# Near pack v1
sofa | UsedFor | sitting
settee | Antonym | floor
floor | UsedFor | standing
stool | IsA | seat
settee | Synonym | sofa
";
/// "settee" points where "floor" does, then "stool", then "sofa".
const VECTORS: &str = "5 3\nsettee 1 0.2 0\nfloor 1 0.21 0\nstool 1 0.3 0.1\nsofa 1 0.5 0.1\nseat 0 0 1\n";

#[test]
fn proposes_a_close_word_and_keeps_what_was_confirmed() {
    let dir = std::env::temp_dir().join(format!("peesoml_near_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("facts.txt"), PACK).unwrap();
    let image = dir.join("pack.hdc");
    let run = |args: &[&str]| {
        let out = Command::new(env!("CARGO_BIN_EXE_peeso-cli")).current_dir(&dir).args(args).output().unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        String::from_utf8(out.stdout).unwrap()
    };
    run(&["compile-pack", "--pack", "facts.txt", "--out", "pack.hdc"]);
    let templates = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/answer.lang");
    let personal = dir.join("p.hdc");
    let open = || Answerer::open_sources(&Sources { conceptnet: vec![image.clone()], ..Sources::default() }, &templates, &personal, Config::default()).unwrap();

    assert_eq!(open().answer("what is a settee used for?").unwrap().tier, Tier::DontKnow, "without the table nothing is proposed");
    fs::write(dir.join("v.txt"), VECTORS).unwrap();
    run(&["compile-near", "--numberbatch", "v.txt", "--concepts", "pack.hdc"]);
    assert!(near::path_of(&image).exists());

    let mut a = open();
    let mut ask = |q: &str| a.answer(q).unwrap().text;
    // The floor is closer but its opposite, and a stool is only something like it.
    assert_eq!(ask("what is a settee used for?"), "Did you mean \"what is a sofa used for?\"");
    assert_eq!(ask("no"), "OK.");
    assert_eq!(ask("where is a settee?"), "I don't know.", "no close word has a place");
    ask("what is a settee used for?");
    assert_eq!(ask("yes"), "Sofa is used for sitting.");
    assert_eq!(open().answer("what is a settee used for?").unwrap().text, "By settee you mean sofa, as you told me. Sofa is used for sitting.");
    // The conversational engine phrases only replies about one plain question: here it would
    // drop "By settee you mean sofa", or mix up the two halves.
    assert_eq!(open().answer("what is a settee used for?").unwrap().intent, Intent::Worked);
    let two = open().answer("what is a sofa used for and what is a floor used for?").unwrap();
    assert_eq!((two.text.as_str(), two.intent), ("A sofa is used for sitting. A floor is used for standing.", Intent::Worked));
    assert!(run(&["alias", "list", "--personal", "p.hdc"]).starts_with("settee means sofa"));
    assert_eq!(run(&["alias", "delete", "settee", "--personal", "p.hdc"]), "Deleted settee.\n");
    assert_eq!(run(&["alias", "list", "--personal", "p.hdc"]), "No confirmed words.\n");

    // A word the safety net blocks gets its label, never a polite stand-in.
    let mut a = open();
    a.net.block("settee", "offensive", "Test list");
    assert!(a.answer("what is a settee?").unwrap().text.starts_with("I'd rather not repeat that word."));
    assert_ne!(a.answer("what is a settee used for?").unwrap().tier, Tier::Asked);

    // What a conversation confirmed goes with it when someone is in danger.
    let mut a = open();
    for q in ["what is a settee used for?", "yes", "I want to die"] {
        a.answer(q).unwrap();
    }
    assert!(open().aliases.items.is_empty());
    fs::remove_dir_all(&dir).unwrap();
}
