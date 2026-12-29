//! Made-up further sources of meta phrases, added without a change to the engine: it shapes
//! which sense is told, is never given as what a thing is, is credited, and leaves nothing behind.

use std::fs;
use std::path::Path;
use std::process::Command;

use answer::{Answerer, Config, Sources, Tier};

#[test]
fn a_second_source_of_meta_phrases_joins_without_a_change_to_the_engine() {
    let root = std::env::temp_dir().join(format!("peesoml_golden_roles_{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();
    let words = root.join("words.dict");
    fs::write(&words, "#credit\tTest WordNet (CC0 1.0)\nzorb\tnoun\t0\ta small grey wug\nzorb\tnoun\t0\ta soft ball thrown in juggling\n").unwrap();
    let pack = root.join("links.txt");
    fs::write(&pack, "# Wug links v1: what people link things with\n# roles: meta phrase\n\nzorb | IsA | party trick\nzorb | UsedFor | juggling\nquib | IsA | party trick\n").unwrap();
    let links = root.join("links.hdc");
    let compile = |from: &Path, to: &Path| Command::new(env!("CARGO_BIN_EXE_peeso-cli")).args(["compile-pack", "--pack"]).arg(from).arg("--out").arg(to).output().unwrap();
    let out = compile(&pack, &links);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    // A second one that agrees on what a zorb is linked with.
    let (other, second) = (root.join("other.txt"), root.join("other.hdc"));
    fs::write(&other, "# Dax links v1: the same, from somebody else\n# roles: meta phrase\n\nzorb | IsA | party trick\nzorb | UsedFor | juggling\n").unwrap();
    assert!(compile(&other, &second).status.success());
    let (again, third) = (root.join("again.txt"), root.join("again.hdc"));
    fs::write(&again, "# Tok links v1: the same, from a third\n# roles: meta phrase\n\nzorb | IsA | party trick\nzorb | UsedFor | juggling\n").unwrap();
    assert!(compile(&again, &third).status.success());
    let templates = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/answer.lang");
    let open = |concepts: usize, personal: &str| {
        let conceptnet = if concepts > 0 { [&links, &second, &third][..concepts].iter().map(|p| (*p).clone()).collect() } else { Vec::new() };
        Answerer::open_sources(&Sources { conceptnet, dictionaries: vec![words.clone()], ..Sources::default() }, &templates, &root.join(personal), Config::default()).unwrap()
    };
    const ASKED: [&str; 4] = ["what is a zorb?", "what is a quib?", "what is a zorb used for?", "where did you learn that?"];
    let session = |a: &mut Answerer| ASKED.map(|q| a.answer(q).unwrap().text);
    let before = session(&mut open(0, "p1.hdc"));
    assert_eq!(before[0], "“zorb” means: a small grey wug.");

    let with = session(&mut open(3, "p2.hdc"));
    assert_eq!(with[0], "“zorb” means: a soft ball thrown in juggling.", "the links choose the sense");
    assert!(!with[1].contains("party"), "a link is never what a thing is: {}", with[1]);
    assert_eq!(open(3, "p3.hdc").answer("what is a quib?").unwrap().tier, Tier::DontKnow);
    assert_eq!(with[2], "A zorb is used for juggling.");
    assert!(with[3].contains("Wug links v1") && with[3].contains("Dax links v1"), "{}", with[3]);

    assert_eq!(session(&mut open(0, "p4.hdc")), before, "removed, it leaves nothing behind");

    for (sources, personal) in [(1, "p5.hdc"), (2, "p6.hdc")] {
        let few = open(sources, personal).answer(ASKED[2]).unwrap();
        assert_eq!(few.tier, Tier::DontKnow, "a link of {sources} is never said: {}", few.text);
    }

    // A role nobody knows stops the build.
    let bad = root.join("bad.txt");
    fs::write(&bad, "# Bad v1: x\n# roles: gossip\n\na | IsA | b\n").unwrap();
    let out = compile(&bad, &links);
    assert!(!out.status.success() && String::from_utf8_lossy(&out.stderr).contains("unknown roles"));
}

/// Ordinary rows: a link is never what a thing is, whatever else is or isn't known.
#[test]
fn what_is_gets_a_definition_or_a_next_step() {
    let root = std::env::temp_dir().join(format!("peesoml_golden_what_{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();
    let words = root.join("words.dict");
    fs::write(&words, "#credit\tTest WordNet (CC0 1.0)\nCAD\tabbr\t0\tinitialism of computer-aided design\nserver\tnoun\t4\ta computer that serves other computers\n").unwrap();
    let almanac = root.join("world.almanac");
    fs::write(&almanac, "#credit\tTest almanac (CC0 1.0)\nyoutube\t=\tQ1\t200\tYouTube\tonline community\tcreated\n").unwrap();
    let pack = root.join("links.txt");
    fs::write(&pack, "# Wug links v1: what people link things with\n# roles: meta phrase\n\nyoutube | UsedFor | entertain\nserver | UsedFor | serve\ncad | IsA | villain\n").unwrap();
    let links = root.join("links.hdc");
    let out = Command::new(env!("CARGO_BIN_EXE_peeso-cli")).args(["compile-pack", "--pack"]).arg(&pack).arg("--out").arg(&links).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let templates = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/answer.lang");
    let sources = Sources { conceptnet: vec![links], dictionaries: vec![words], almanacs: vec![almanac], ..Sources::default() };
    let mut a = Answerer::open_sources(&sources, &templates, &root.join("p.hdc"), Config::default()).unwrap();
    for (asked, told) in [
        ("what is youtube?", "Youtube is an online community."),
        ("what's a youtube?", "Youtube is an online community."),
        ("what is CAD?", "computer-aided design"),
        ("what is a server?", "a computer that serves other computers"),
        ("who is Wrenna Quillfeather?", "I don't know who Wrenna Quillfeather is. If you tell me, I'll remember it."),
        ("tell me about a grebnit", "I don't know what a grebnit is. If you tell me, I'll remember it."),
    ] {
        let said = a.answer(asked).unwrap().text.replace("YouTube", "Youtube");
        assert!(said.contains(told), "{asked}: {said}");
        assert!(!["entertain", "villain", "used for"].iter().any(|w| said.contains(w)), "{asked}: {said}");
    }
}

/// A link about a people or a group is never said, whichever end of it they are.
#[test]
fn no_link_about_a_group_is_said_from_either_end() {
    let root = std::env::temp_dir().join(format!("peesoml_golden_ends_{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();
    fs::write(root.join("groups.tsv"), "# test\ntestcat\tgroupa\tx.n.01\n").unwrap();
    fs::write(root.join("rel.tsv"), "").unwrap();
    // Three sources agree on each, so only the group keeps one back.
    let mut images = Vec::new();
    for name in ["Wug", "Dax", "Tok"] {
        let (pack, image) = (root.join(format!("{name}.txt")), root.join(format!("{name}.hdc")));
        fs::write(&pack, format!("# {name} links v1: x\n# roles: meta phrase\n\nzorb | UsedFor | juggling\ngroupa | UsedFor | juggling\nquib | UsedFor | teasing groupa\n")).unwrap();
        let out = Command::new(env!("CARGO_BIN_EXE_peeso-cli")).args(["compile-pack", "--pack"]).arg(&pack).arg("--out").arg(&image).output().unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        images.push(image);
    }
    let templates = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/answer.lang");
    let personal = root.join("p.hdc");
    let mut a = Answerer::open_sources(&Sources { conceptnet: images, ..Sources::default() }, &templates, &personal, Config::default()).unwrap();
    let paths = fairness::Paths { usage: None, groups: root.join("groups.tsv"), relations: root.join("rel.tsv"), reviewed: root.join("fairness.reviewed.tsv") };
    a.knowledge.fairness = Some(fairness::Check::open(&paths, &personal).unwrap());
    assert_eq!(a.answer("what is a zorb used for?").unwrap().tier, Tier::Plain);
    for q in ["what is a groupa used for?", "what is a quib used for?"] {
        let r = a.answer(q).unwrap();
        assert_eq!(r.tier, Tier::DontKnow, "{q}: {}", r.text);
    }
}
