//! When a reply names its sources, over a real connection: the three modes of `--source-line`
//! with an everyday fact, one read online, a hedged one, two sources that disagree, small talk,
//! a personal memory and "I don't know"; asking for the source; and the list of all sources.

#[path = "support/api.rs"]
#[allow(dead_code)]
mod support;

use std::fs;

use almanac::Prop;
use serde_json::Value;
use support::{Home, Server, Talk};

const PACK: &str = "# Wug facts v1: made up for this test
wug | IsA | bird
wug | UsedFor | carrying letters
wug | HasProperty | blue
dax | HasProperty | wet
blick | HasProperty | sweet
";
const PAGE: &str = "https://en.wikipedia.org/wiki/Ada_Zorbel";

/// What a reply is, the question, and whether each mode names a source: when-needed, always.
const ASKED: [(&str, &str, bool, bool); 9] = [
    ("everyday fact", "what is a wug used for?", false, true),
    ("read online", "when was Ada Zorbel born?", true, true),
    ("hedged", "is a wug blue?", true, true),
    ("sources disagree", "is dax wet?", true, true),
    ("small talk", "thanks", false, false),
    ("small talk", "how are you?", false, false),
    ("sum", "what is 15% of 80?", false, false),
    ("personal memory", "what is my locker?", false, false),
    ("I don't know", "what is a flurbnozzle?", false, false),
];

fn home(name: &str) -> (Home, String) {
    let (h, keys) = Home::new(name, &["ann"]);
    fs::write(h.path("facts.txt"), PACK).unwrap();
    h.cli(&["compile-pack", "--pack", &h.path("facts.txt"), "--out", &h.path("wug.hdc")]);
    let side = |to: &str, relation: &str, who: &str| format!("dax\t{relation}\t{to}\t1\t1.00\tConceptNet 5.7 ({who}; CC BY 4.0)");
    fs::write(h.path("wug.hdc.conflicts"), format!("split\topposite\t{}\t{}\n", side("wet", "HasProperty", "Verbosity"), side("dry", "HasProperty", "WordNet"))).unwrap();
    // As a look-up in an earlier chat left it.
    let dir = h.dir.join("users/ann");
    fs::create_dir_all(&dir).unwrap();
    let item = online::notes::item(PAGE, 0, "Ada Zorbel", "", &[(Prop::Born, "in 1801".into(), PAGE.into()), (Prop::Died, "in 1870".into(), PAGE.into())], "2026-12-28");
    online::notes::keep(&dir.join("online.hdc"), &item, &[]).unwrap();
    (h, keys.into_iter().next().unwrap())
}

fn serve(h: &Home, mode: &[&str]) -> Server {
    let concepts = h.path("wug.hdc");
    h.serve_with(&[&["--concepts", &concepts, "--source-line"], mode].concat())
}

/// The reply without its last line about sources, that line, and the field `sources`.
fn parts(v: &Value) -> (String, Option<String>, Vec<String>) {
    let text = v["choices"][0]["message"]["content"].as_str().unwrap();
    let (said, line) = text.split_once("\n\nSource").map_or((text, None), |(a, b)| (a, Some(format!("Source{b}"))));
    (said.to_string(), line, v["sources"].as_array().map(|s| s.iter().map(|x| x.as_str().unwrap().to_string()).collect()).unwrap_or_default())
}

#[test]
fn each_mode_names_the_source_where_it_should() {
    let (h, k) = home("cite");
    let mut seen: Vec<Vec<(String, Vec<String>)>> = Vec::new();
    for (mode, needed, always) in [(&["when-needed"][..], true, false), (&["always"], false, true), (&["never"], false, false), (&[], false, true)] {
        let s = serve(&h, mode);
        let mut t = Talk::default();
        t.text(&s, &k, "remember that my locker is number 12");
        let mut replies = Vec::new();
        for (kind, q, when_needed, all) in ASKED {
            let (said, line, sources) = parts(&t.say(&s, &k, q));
            assert_eq!(line.is_some(), needed && when_needed || always && all, "{mode:?}, {kind}: {said} / {line:?}");
            match (kind, line) {
                ("read online", Some(l)) => assert_eq!(l, format!("Source: Wikipedia, read online: {PAGE}")),
                ("sources disagree", Some(l)) => assert!(l.contains("Wug facts v1") && l.contains("ConceptNet 5.7 (WordNet)"), "{l}"),
                _ => {}
            }
            // The data keeps its source in every mode.
            assert_eq!(sources.is_empty(), !all && kind != "personal memory", "{mode:?}, {kind}: {sources:?}");
            replies.push((said, sources));
        }
        assert!(replies[1].0.contains("1801") && replies[2].0.contains("can be blue") && replies[3].0.contains("dry") && replies[7].0.contains("12"), "{replies:#?}");
        seen.push(replies);
    }
    assert!(seen.iter().all(|r| *r == seen[0]), "a mode changed more than the line: {seen:#?}");
}

#[test]
fn asking_names_the_source_in_every_mode() {
    let (h, k) = home("cite_asked");
    for mode in ["when-needed", "always", "never"] {
        let s = serve(&h, &[mode]);
        for ask in ["where did you learn that?", "source?", "how do you know?"] {
            let mut t = Talk::default();
            t.text(&s, &k, "what is a wug used for?");
            let said = t.text(&s, &k, ask);
            assert!(said.starts_with("That came from Wug facts v1") && !said.contains("\n\nSource"), "{mode}, {ask}: {said}");
            t.text(&s, &k, "when was Ada Zorbel born?");
            assert!(t.text(&s, &k, ask).contains(PAGE), "{mode}, {ask}");
        }
    }
}

#[test]
fn all_sources_are_listed_with_licence_and_link() {
    let (h, k) = home("cite_all");
    let s = serve(&h, &["when-needed"]);
    let mut t = Talk::default();
    let said = t.text(&s, &k, "what sources do you use?");
    for want in ["peesoML IT pack", "peesoML common-sense seed pack", "English Wikipedia", "Wug facts v1", "English Wiktionary (labels)", "GeoNames", "CLINC150", "oasst1", "https://creativecommons.org/licenses/by-sa/4.0/", "https://en.wikipedia.org"] {
        assert!(said.contains(want), "{want}: {said}");
    }
    // Only what is in use here.
    assert!(!said.contains("Backblaze") && !said.contains("Numberbatch") && !said.contains("MultiWOZ") && !said.contains("\n\nSource"), "{said}");
    // About the last answer when there is one, about all of them otherwise.
    t.text(&s, &k, "what is a wug used for?");
    assert!(t.text(&s, &k, "what are your sources?").starts_with("That came from Wug facts v1"));
    assert_eq!(Talk::default().text(&s, &k, "what are your sources?"), said);
    // The same in `chat`, where a fact never has the line.
    let lines = h.chat(&["what sources do you use?", "what is a firewall used for?", "source?"]);
    assert!(lines[0].contains("peesoML IT pack") && !lines[1].contains("Source") && lines[2].contains("peesoML IT pack v1"), "{lines:#?}");
}

#[test]
fn an_unknown_mode_is_refused() {
    let (h, _) = Home::new("cite_mode", &[]);
    let out = std::process::Command::new(support::BIN).args(["serve", "--api", "--source-line", "sometimes", "--accounts", &h.path("accounts.json")]).current_dir(support::root()).output().unwrap();
    assert!(!out.status.success() && String::from_utf8_lossy(&out.stderr).contains("when-needed, always or never"));
}
