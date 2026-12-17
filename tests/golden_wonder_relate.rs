use std::fs;
use std::path::Path;

use codec_lang::encode_phrase_with_ngrams;
use storage_mmap::{
    NodeMeta, RESTING_SALIENCE_Q16, ReadOnlyBase, Relation, SUPERBLOCK_FLAG_READ_ONLY_BASE, SynapseEdge,
    write_hdc_file_with_flags,
};
use wonder::ConceptMemory;
use wonder::encode::memory::DEFAULT_FUZZY_THRESHOLD;
use wonder::relate::{Evidence, format_why, load_names, load_sources, what, why};

const NAMES: &[&str] = &["fire", "smoke", "heat", "spark", "match", "oxygen", "chemical reaction", "fireplace", "stone"];

fn id(name: &str) -> u64 {
    7_000 + NAMES.iter().position(|n| *n == name).unwrap() as u64
}

fn build(path: &Path, with_source: bool) {
    let typed = |from: &str, rel: Relation, to: &str| (from.to_string(), rel, to.to_string());
    let facts = [
        typed("fire", Relation::Causes, "smoke"),
        typed("fire", Relation::Causes, "heat"),
        typed("fire", Relation::IsA, "chemical reaction"),
        typed("fire", Relation::AtLocation, "fireplace"),
        typed("fire", Relation::HasPrerequisite, "oxygen"),
        typed("spark", Relation::Causes, "fire"),
        typed("match", Relation::Causes, "spark"),
    ];
    let idx = |n: &str| NAMES.iter().position(|x| *x == n).unwrap() as u32;
    let (mut edges, mut metas) = (Vec::new(), Vec::new());
    for name in NAMES {
        let start = edges.len() as u32;
        for (from, rel, to) in &facts {
            if from == name {
                edges.push(SynapseEdge { target_idx: idx(to), weight_q15: 8_000, delay_ticks: 1, plasticity_flags: 0 }.with_relation(*rel));
            }
        }
        metas.push(NodeMeta {
            concept_id: id(name),
            edge_start: start,
            edge_len: (edges.len() as u32 - start) as u16,
            flags: ReadOnlyBase as u16,
            base_potential: 0.1,
            base_salience_q16: RESTING_SALIENCE_Q16,
            plasticity_flags: 0,
            tag: 0,
            last_spike_tick: 0,
        });
    }
    let vectors: Vec<_> = NAMES.iter().map(|n| encode_phrase_with_ngrams(n)).collect();
    write_hdc_file_with_flags(path, SUPERBLOCK_FLAG_READ_ONLY_BASE, &vectors, &metas, &edges).unwrap();
    let mut lang = String::from("lang = \"en\"\n");
    for n in NAMES {
        lang.push_str(&format!("realize {} [text] => \"[ConceptNet] {n}\"\n", id(n)));
    }
    fs::write(format!("{}.lang", path.display()), lang).unwrap();
    if with_source {
        fs::write(format!("{}.source", path.display()), "dataset = ConceptNet 5.7\nlicense = CC BY-SA 4.0\n").unwrap();
    }
}

#[test]
fn what_returns_only_the_requested_relation_and_why_walks_causes_back() {
    let root = std::env::temp_dir().join("peesoml_golden_wonder_relate");
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();
    let image = root.join("graph.hdc");
    build(&image, true);
    let refs = [image.as_path()];
    let memory = ConceptMemory::open(&refs, DEFAULT_FUZZY_THRESHOLD).unwrap();
    let sources = load_sources(&refs);
    let names = load_names(&refs).unwrap();
    assert_eq!(sources, vec!["ConceptNet 5.7 (CC BY-SA 4.0)".to_string()]);
    assert_eq!(names[&id("chemical reaction")], "chemical reaction");

    // "What does fire cause?"
    let causes = what(&memory, id("fire"), Relation::Causes, &sources);
    let mut got: Vec<u64> = causes.iter().map(|(e, _)| e.to).collect();
    got.sort_unstable();
    assert_eq!(got, vec![id("smoke"), id("heat")]);
    for (e, score) in &causes {
        assert_eq!((e.relation, e.evidence), (Relation::Causes, Evidence::Read));
        assert_eq!(e.source, "ConceptNet 5.7 (CC BY-SA 4.0)");
        assert!(*score > 0.6, "role probe recognises true targets ({score:.3})");
    }
    let isa: Vec<u64> = what(&memory, id("fire"), Relation::IsA, &sources).iter().map(|(e, _)| e.to).collect();
    assert_eq!(isa, vec![id("chemical reaction")]);
    assert!(what(&memory, id("stone"), Relation::Causes, &sources).is_empty());

    // "Why fire?": spark causes it, it needs oxygen, and a match causes the spark (2 hops).
    let chains = why(&memory, id("fire"), 2, 5, &sources);
    let ends: Vec<(usize, Relation, u64)> = chains
        .iter()
        .map(|c| {
            let e = c.last().unwrap();
            (c.len(), e.relation, if e.relation == Relation::Causes { e.from } else { e.to })
        })
        .collect();
    assert!(ends.contains(&(1, Relation::Causes, id("spark"))));
    assert!(ends.contains(&(1, Relation::HasPrerequisite, id("oxygen"))));
    assert!(ends.contains(&(2, Relation::Causes, id("match"))));
    assert!(chains.iter().all(|c| c.len() <= 2));
    let text = format_why(&names, id("fire"), &chains);
    assert!(text.contains("fire <- caused by <- spark <- caused by <- match"), "{text}");
    assert!(text.contains("read") && text.contains("CC BY-SA 4.0"));
    assert!(why(&memory, id("stone"), 2, 5, &sources).is_empty());

    // Without a .source file the credit is "unknown dataset", never a guess.
    let bare = root.join("bare.hdc");
    build(&bare, false);
    assert_eq!(load_sources(&[bare.as_path()]), vec!["unknown dataset".to_string()]);
}
