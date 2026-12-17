//! The matching rules on a small image with an exact-names sidecar: whole names only, no
//! vector-collision matches, lemmas before fuzzy, strict fuzzy, name tokens kept apart.

use std::fs;

use codec_lang::encode_phrase_with_ngrams;
use storage_mmap::{NodeMeta, RESTING_SALIENCE_Q16, ReadOnlyBase, SUPERBLOCK_FLAG_READ_ONLY_BASE, write_hdc_file_with_flags};
use wonder::ConceptMemory;
use wonder::encode::memory::DEFAULT_FUZZY_THRESHOLD;
use wonder::encode::{MatchKind, match_paragraph};

const NAMES: &[&str] = &["men", "x men", "men's", "man", "begin", "vegan", "head", "head to head", "home", "in home",
    "sashimi", "harbour", "harbor master", "able", "usa", "lighthouse"];

#[test]
fn matches_whole_names_lemmas_and_keeps_names_apart() {
    let root = std::env::temp_dir().join("peesoml_golden_wonder_match");
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();
    let image = root.join("cn.hdc");
    let id = |n: &str| 500 + NAMES.iter().position(|x| *x == n).unwrap() as u64;
    let vectors: Vec<_> = NAMES.iter().map(|n| encode_phrase_with_ngrams(n)).collect();
    let metas: Vec<_> = NAMES
        .iter()
        .map(|n| NodeMeta {
            concept_id: id(n),
            edge_start: 0,
            edge_len: 0,
            flags: ReadOnlyBase as u16,
            base_potential: 0.1,
            base_salience_q16: RESTING_SALIENCE_Q16,
            plasticity_flags: 0,
            tag: 0,
            last_spike_tick: 0,
        })
        .collect();
    write_hdc_file_with_flags(&image, SUPERBLOCK_FLAG_READ_ONLY_BASE, &vectors, &metas, &[]).unwrap();
    let names: String = NAMES.iter().map(|n| format!("{}\t{n}\n", id(n))).collect();
    fs::write(format!("{}.names", image.display()), names).unwrap();
    let mut lang = String::from("lang = \"en\"\n");
    for w in NAMES.iter().flat_map(|n| n.split(' ')).filter(|w| w.len() >= 3) {
        lang.push_str(&format!("bind \"{w}\" -> \"{w}\"\n"));
    }
    fs::write(format!("{}.lang", image.display()), lang).unwrap();

    let text = "The men began the long walk home. At the harbour the Kashima crew saw lighthousee lights; \
                the harbor master was unable to help.";
    let mut memory = ConceptMemory::open(&[image.as_path()], DEFAULT_FUZZY_THRESHOLD).unwrap();
    let m = match_paragraph(&mut memory, text);
    let got: Vec<(String, u64, MatchKind)> = m.matches.iter().map(|x| (x.surface.clone(), x.concept, x.kind.clone())).collect();
    assert!(got.contains(&("men".into(), id("men"), MatchKind::Exact)), "{got:?}");
    assert!(got.contains(&("began".into(), id("begin"), MatchKind::Lemma)), "{got:?}");
    assert!(got.contains(&("home".into(), id("home"), MatchKind::Exact)), "{got:?}");
    assert!(got.contains(&("harbor master".into(), id("harbor master"), MatchKind::Phrase)), "{got:?}");
    // One trailing typo in a long word clears 0.85 and keeps its first letter.
    assert!(got.contains(&("lighthousee".into(), id("lighthouse"), MatchKind::Fuzzy)), "{got:?}");
    // Never: collisions, other-first-letter fuzzy, dropped negating prefix, fuzzy names.
    for bad in ["x men", "men's", "vegan", "in home", "able", "sashimi", "head to head"] {
        assert!(got.iter().all(|g| g.1 != id(bad)), "matched {bad}: {got:?}");
    }
    assert_eq!(m.names, vec!["kashima".to_string()]);
    assert!(m.unmatched.contains(&"unable".to_string()));

    // The Phase 2 matcher looked names up by phrase vector, and these three share one vector,
    // so it could not tell them apart (which one it returned depended on table order).
    let legacy = ConceptMemory::open_legacy(&[image.as_path()]).unwrap();
    assert_eq!(legacy.exact("men"), legacy.exact("x men"));
    assert_eq!(legacy.exact("men"), legacy.exact("men's"));
    assert_ne!(memory.exact("x men"), memory.exact("men"));
}
