//! The repository's conversational engine data files parse, and every phrased relation has variants.

use std::path::Path;

use peeso_converse::handwritten;
use peeso_converse::phrasing::Variants;
use peeso_converse::split::parse_list;
use peeso_converse::surface::PHRASED;

fn data(name: &str) -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/converse").join(name)
}

#[test]
fn handwritten_replies_parse() {
    let pairs = handwritten::load(&data("handwritten.tsv")).unwrap();
    assert!(pairs.len() >= 60);
    // Hand-written lines never stand in for replies the conversational engine must not phrase.
    assert!(pairs.iter().all(|(f, _)| !matches!(f.reply, peeso_converse::frame::ReplyType::DontKnow | peeso_converse::frame::ReplyType::Ack)));
}

#[test]
fn every_phrased_relation_has_variants() {
    let v = Variants::load(&data("phrasing.lang")).unwrap();
    for r in PHRASED {
        assert!(!v.get(r, 1).is_empty(), "{r} has no one-object variant");
        assert!(!v.get(r, 2).is_empty(), "{r} has no many-object variant");
    }
    for key in ["is_property.yes", "is_property.no", "is_property.none_known", "what_if.direct", "what_if.both", "what_if.indirect", "why.step", "why@unsure", "UsedFor@probably"] {
        assert!(!v.get(key, 1).is_empty(), "{key} has no variants");
    }
}

#[test]
fn word_lists_parse() {
    assert!(parse_list(&std::fs::read_to_string(data("sensitive.txt")).unwrap()).len() > 20);
    let slang = std::fs::read_to_string(data("slang.tsv")).unwrap();
    assert!(slang.lines().filter(|l| !l.starts_with('#')).all(|l| l.split('\t').count() == 2));
}
