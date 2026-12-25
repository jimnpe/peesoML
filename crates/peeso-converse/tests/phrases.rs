//! The phrase rules (repo admin, 2026-12-22): a content phrase must be a fact span of the frame, not
//! just share its words; no fragments; nothing said twice. Pair 41 of blind set 3 is a
//! regression test, and a seeded batch of word-shuffled near-misses must all fail.

use std::path::Path;

use peeso_converse::Frame;
use peeso_converse::allowed::Allowed;
use peeso_converse::check::Checker;
use peeso_converse::grammar::Grammar;
use peeso_converse::nn::vocab::tokens;
use peeso_converse::phrasing::{Variants, fill};
use peeso_converse::required::Rules;
use peeso_converse::spans::{MIN_SEEN, Spans};

fn root(p: &str) -> String {
    format!("{}/../../{p}", env!("CARGO_MANIFEST_DIR"))
}

fn frame(json: &str) -> Frame {
    serde_json::from_str(json).unwrap()
}

fn fact(q: &str, subject: &str, rel: &str, objects: &[&str], extra: &str) -> Frame {
    let objs: Vec<String> = objects.iter().map(|o| format!(r#"{{"name":"{o}"}}"#)).collect();
    frame(&format!(r#"{{"reply":"answer","question":"{q}","subject":{{"name":"{subject}"}},"relation":"{rel}","objects":[{}],"confidence":"plain"{extra}}}"#, objs.join(",")))
}

/// Frames of several kinds, each with every phrasing variant written out.
fn written() -> Vec<(Frame, String)> {
    let v = Variants::load(Path::new(&root("data/converse/phrasing.lang"))).unwrap();
    let g = Grammar::from_articles(Default::default());
    let mut frames = Vec::new();
    for (s, o) in [("dog", "animal"), ("cat", "pet"), ("oak", "tree")] {
        for r in ["IsA", "HasProperty", "UsedFor", "CapableOf", "AtLocation", "HasPrerequisite", "Antonym"] {
            frames.push(fact("what_is", s, r, &[o], ""));
            frames.push(fact("what_is", s, r, &[o, "thing"], ""));
        }
    }
    for (s, o) in [("returning to work", "going off strike"), ("rain", "cloud"), ("fire", "spark")] {
        frames.push(fact("causes_of", s, "Causes", &[o], r#","incoming":true"#));
    }
    for (s, y, o) in [("cat", "dog", "pet"), ("oak", "pine", "tree"), ("apple", "pear", "fruit")] {
        frames.push(frame(&format!(r#"{{"reply":"answer","question":"common","subject":{{"name":"{s}"}},"other":{{"name":"{y}"}},"relation":"IsA","objects":[{{"name":"{o}"}}],"confidence":"plain"}}"#)));
    }
    let mut out = Vec::new();
    for f in frames {
        let Some(key) = v.key(&f) else { continue };
        for body in v.get(&key, f.objects.len()) {
            if let Some(s) = fill(body, &f, &g, "and") {
                out.push((f.clone(), s));
            }
        }
    }
    out
}

fn checker(spans: Spans) -> Checker {
    let v = Variants::load(Path::new(&root("data/converse/phrasing.lang"))).unwrap();
    let extras = std::fs::read_to_string(root("data/converse/allowed.txt")).unwrap();
    Checker { rules: Rules::load(Path::new(&root("data/converse/required.txt"))).unwrap(), allowed: Allowed::build(&v, &extras).unwrap(), memory: None, grammar: None, content: None, spans: Some(spans) }
}

fn learned(pairs: &[(Frame, String)]) -> Spans {
    let mut sp = Spans::default();
    for (f, s) in pairs {
        for _ in 0..MIN_SEEN {
            sp.add(f, s);
        }
    }
    sp
}

#[test]
fn written_phrasings_pass_and_pair_41_fails() {
    let pairs = written();
    assert!(pairs.len() > 100, "only {} sentences", pairs.len());
    let mut c = checker(learned(&pairs));
    for (f, s) in &pairs {
        let v = c.check(f, s);
        assert!(v.ok(), "{s:?} failed: {:?}", v.reasons);
    }
    // Blind set 3, pair 41: every word is the frame's, but the phrases are not.
    let f = fact("causes_of", "returning to work", "Causes", &["going off strike"], r#","incoming":true"#);
    let v = c.check(&f, "Returning off strike can cause returning to work. From going off strike.");
    assert!(!v.ok());
    assert!(v.reasons.iter().any(|r| r.starts_with("partial name")), "{:?}", v.reasons);
    assert!(v.reasons.iter().any(|r| r.starts_with("fragment")), "{:?}", v.reasons);
    assert!(c.check(&f, "Going off strike can cause returning to work.").ok());
    // Plurals agree: "are both cookies", never "are both cookie".
    let both = frame(r#"{"reply":"answer","question":"common","subject":{"name":"cat"},"other":{"name":"dog"},"relation":"IsA","objects":[{"name":"pet"}],"confidence":"plain"}"#);
    assert!(c.check(&both, "A cat and a dog are both pets.").ok());
    assert!(!c.check(&both, "A cat and a dog are both pet.").ok());
    // Repeated and leftover clauses.
    let isa = fact("what_is", "dog", "IsA", &["animal"], "");
    assert!(!c.check(&isa, "A dog is an animal. A dog is an animal.").ok());
    assert!(!c.check(&isa, "A dog is an animal and an animal.").ok());
    assert!(!c.check(&isa, "A dog is an animal. An animal.").ok());
}

/// A small fixed-seed generator, so the batch is the same on every run.
fn shuffle(words: &mut [String], seed: &mut u64) {
    for i in (1..words.len()).rev() {
        *seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        let j = usize::try_from(*seed >> 33).unwrap_or(0) % (i + 1);
        words.swap(i, j);
    }
}

#[test]
fn word_shuffled_near_misses_all_fail() {
    let pairs = written();
    let mut c = checker(learned(&pairs));
    let mut seed = 0x5eed_u64;
    let (mut tried, mut passed) = (0, Vec::new());
    for (f, s) in &pairs {
        let toks = tokens(s);
        let bare = |t: &[String]| t.iter().filter(|w| !matches!(w.as_str(), "a" | "an" | "the")).cloned().collect::<Vec<_>>();
        for _ in 0..5 {
            let mut t = toks.clone();
            shuffle(&mut t, &mut seed);
            // A shuffle that only moved an article is fixed by the a/an pass, not a near-miss.
            if bare(&t) == bare(&toks) {
                continue;
            }
            let mut text = t.join(" ");
            if let Some(first) = text.get(..1) {
                text = first.to_uppercase() + &text[1..];
            }
            tried += 1;
            if c.check(f, &text).ok() {
                passed.push(text);
            }
        }
    }
    assert!(tried > 300, "only {tried} near-misses");
    assert!(passed.is_empty(), "{} of {tried} near-misses passed: {:?}", passed.len(), &passed[..passed.len().min(10)]);
}
