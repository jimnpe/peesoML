use std::fs;
use std::path::{Path, PathBuf};

use codec_lang::encode_phrase_with_ngrams;
use storage_mmap::{
    NodeMeta, SynapseEdge, RESTING_SALIENCE_Q16, ReadOnlyBase, SUPERBLOCK_FLAG_READ_ONLY_BASE, write_hdc_file_with_flags,
};
use wonder::encode::memory::DEFAULT_FUZZY_THRESHOLD;
use wonder::encode::store::read_encoded;
use wonder::fetch::manifest::{BookStatus, Manifest, ManifestRecord};
use wonder::fetch::paragraphs::Paragraph;
use wonder::fetch::spool::{spool_path, write_book};
use wonder::{
    ConceptMemory, DataPaths, VectorConfig, VectorKind, encode_paragraph, encode_pending, paragraph_vector,
    paragraph_vector_with,
};

const CONCEPTS: &[&str] = &[
    "sea", "wave", "tide", "shore", "fish", "boat", "salt water", "storm", "sailor", "deck",
    "clock", "gear", "spring", "pendulum", "oil", "tooth", "wheel", "time", "winter",
    "cow", "barn", "hay", "field", "farmer",
];

const SEA_A: &str = "The tide came in over the shore and the waves broke against the boat, while the \
                     sailors hauled salt water from the deck.";
const SEA_B: &str = "Fish swam below the waves, and a storm pushed the boat back toward the shore as \
                     the tide turned.";
const CLOCK_C: &str = "The clock stopped in winter when the oil thickened, so the gear and the spring \
                       could not turn the wheel.";
const CLOCK_D: &str = "The pendullum swung, each gear tooth advanced the wheel, and the clock kept good time.";

fn concept_id(phrase: &str) -> u64 {
    1_000 + CONCEPTS.iter().position(|c| *c == phrase).expect("known concept") as u64
}

/// Builds a ConceptNet-style read-only image whose nodes are n-gram phrase vectors.
fn build_image(path: &Path) {
    let vectors: Vec<_> = CONCEPTS.iter().map(|c| encode_phrase_with_ngrams(c)).collect();
    let metas: Vec<_> = CONCEPTS
        .iter()
        .map(|c| NodeMeta {
            concept_id: concept_id(c),
            edge_start: 0,
            edge_len: 0,
            flags: ReadOnlyBase as u16,
            base_potential: 0.10,
            base_salience_q16: RESTING_SALIENCE_Q16,
            plasticity_flags: 0,
            tag: 0,
            last_spike_tick: 0,
        })
        .collect();
    write_hdc_file_with_flags(path, SUPERBLOCK_FLAG_READ_ONLY_BASE, &vectors, &metas, &[]).unwrap();
    // ConceptNet-style sidecar: identity bindings for every word (the fuzzy vocabulary).
    let mut lang = String::from("lang = \"en\"\n");
    for word in CONCEPTS.iter().flat_map(|c| c.split(' ')) {
        lang.push_str(&format!("bind \"{word}\" -> \"{word}\"\n"));
    }
    fs::write(format!("{}.lang", path.display()), lang).unwrap();
}

fn root(name: &str) -> PathBuf {
    let root = std::env::temp_dir().join(name);
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();
    root
}

fn ids(concepts: &[(u64, u16)]) -> Vec<u64> {
    concepts.iter().map(|(id, _)| *id).collect()
}

#[test]
fn same_topic_paragraphs_are_more_similar_than_unrelated_ones() {
    let root = root("peesoml_golden_wonder_encode_sim");
    let image = root.join("base.hdc");
    build_image(&image);
    let mut memory = ConceptMemory::open(&[image.as_path()], DEFAULT_FUZZY_THRESHOLD).unwrap();

    let a = encode_paragraph(&mut memory, SEA_A);
    let b = encode_paragraph(&mut memory, SEA_B);
    let c = encode_paragraph(&mut memory, CLOCK_C);
    let d = encode_paragraph(&mut memory, CLOCK_D);

    // Multi-word phrase and plural resolve to concepts.
    for p in ["salt water", "wave", "sailor", "tide", "shore", "boat", "deck"] {
        assert!(ids(&a).contains(&concept_id(p)), "{p} missing from {a:?}");
    }
    // "pendullum" scores 0.76 against "pendulum": below the 0.85 fuzzy bar, so unmatched.
    assert!(!ids(&d).contains(&concept_id("pendulum")), "fuzzy match below 0.85 accepted: {d:?}");
    assert!(!ids(&a).contains(&concept_id("clock")));

    let [va, vb, vc, vd] = [&a, &b, &c, &d].map(|p| paragraph_vector(&memory, p).expect("has concepts"));
    let (same_sea, same_clock) = (va.similarity(&vb), vc.similarity(&vd));
    let cross = [va.similarity(&vc), va.similarity(&vd), vb.similarity(&vc), vb.similarity(&vd)];
    println!("sea/sea={same_sea:.3} clock/clock={same_clock:.3} cross={cross:.3?}");
    for x in cross {
        assert!(same_sea > x + 0.03 && same_clock > x + 0.03, "same-topic not clearly closer");
    }
    let none = encode_paragraph(&mut memory, "Nothing here matches anything.");
    assert!(paragraph_vector(&memory, &none).is_none());
}

/// Same topic, no shared words: only the concept graph (fish → sea, soldier → army) can tell.
#[test]
fn graph_neighbours_link_same_topic_paragraphs_without_shared_words() {
    const WORDS: &[&str] = &["sea", "fish", "gull", "crab", "shell", "army", "soldier", "rifle", "cannon", "general"];
    let hub = |w: &str| if WORDS[..5].contains(&w) { 0u32 } else { 5 };
    let root = root("peesoml_golden_wonder_encode_graph");
    let image = root.join("graph.hdc");
    let vectors: Vec<_> = WORDS.iter().map(|w| encode_phrase_with_ngrams(w)).collect();
    let mut edges = Vec::new();
    let mut metas = Vec::new();
    for (i, w) in WORDS.iter().enumerate() {
        let start = edges.len() as u32;
        if hub(w) != i as u32 {
            edges.push(SynapseEdge { target_idx: hub(w), weight_q15: 16_000, delay_ticks: 1, plasticity_flags: 0 });
        }
        metas.push(NodeMeta {
            concept_id: 500 + i as u64,
            edge_start: start,
            edge_len: (edges.len() as u32 - start) as u16,
            flags: ReadOnlyBase as u16,
            base_potential: 0.10,
            base_salience_q16: RESTING_SALIENCE_Q16,
            plasticity_flags: 0,
            tag: 0,
            last_spike_tick: 0,
        });
    }
    write_hdc_file_with_flags(&image, SUPERBLOCK_FLAG_READ_ONLY_BASE, &vectors, &metas, &edges).unwrap();
    let mut memory = ConceptMemory::open(&[image.as_path()], DEFAULT_FUZZY_THRESHOLD).unwrap();
    assert_eq!(memory.neighbours(501, 3), vec![(500, 16_000.0 / 32_767.0)]);

    let texts = ["The fish swam under the gull.", "A crab hid in the shell.", "The soldier cleaned his rifle.", "The general fired the cannon."];
    let bags: Vec<_> = texts.iter().map(|t| encode_paragraph(&mut memory, t)).collect();
    for k in [0, 3] {
        let v: Vec<_> = bags.iter().map(|b| paragraph_vector_with(&memory, b, &VectorConfig { kind: VectorKind::Atomic, neighbours: k, idf: None }).unwrap()).collect();
        let same = (v[0].similarity(&v[1]) + v[2].similarity(&v[3])) / 2.0;
        let cross = (v[0].similarity(&v[2]) + v[1].similarity(&v[3])) / 2.0;
        println!("neighbours={k}: same-topic {same:.3} cross-topic {cross:.3}");
        if k == 0 {
            assert!((same - cross).abs() < 0.03, "without the graph the topics are indistinguishable");
        } else {
            assert!(same > cross + 0.05, "graph neighbours should pull same-topic paragraphs together");
        }
    }
}

#[test]
fn encode_pending_stores_concepts_only_and_deletes_text() {
    let root = root("peesoml_golden_wonder_encode_pending");
    let image = root.join("base.hdc");
    build_image(&image);
    let image_before = fs::read(&image).unwrap();
    let paths = DataPaths::new(&root.join("data"));
    let mut manifest = Manifest::open(&paths.manifest).unwrap();

    let paras: Vec<Paragraph> = [(Some(1), SEA_A), (Some(1), SEA_B), (Some(2), CLOCK_C), (Some(2), CLOCK_D)]
        .into_iter()
        .map(|(chapter, text)| Paragraph { chapter, text: text.to_string() })
        .collect();
    write_book(&paths.spool_dir, 77, &paras).unwrap();
    manifest
        .append(ManifestRecord {
            id: 77,
            status: BookStatus::Fetched,
            paragraphs: 4,
            chapters: 2,
            bytes: 400,
            unix_time: 0,
            title: "Sample Book Seven".into(),
            authors: "Nobody, A.".into(),
            issued: "2024-01-01".into(),
            rights: "Public domain in the USA.".into(),
        })
        .unwrap();

    let mut memory = ConceptMemory::open(&[image.as_path()], DEFAULT_FUZZY_THRESHOLD).unwrap();
    let stats = encode_pending(&paths, &mut manifest, &mut memory, usize::MAX, || false).unwrap();
    assert_eq!((stats.books, stats.paragraphs, stats.paragraphs_without_concepts), (1, 4, 0));

    // Text is gone, the manifest says encoded, and a reopened manifest agrees.
    assert!(!spool_path(&paths.spool_dir, 77).exists());
    assert_eq!(Manifest::open(&paths.manifest).unwrap().get(77).unwrap().status, BookStatus::Encoded);
    // The concept image is untouched.
    assert_eq!(fs::read(&image).unwrap(), image_before);

    let book = read_encoded(&paths.encoded_dir, 77).unwrap();
    assert_eq!(book.paragraphs.len(), 4);
    assert_eq!(book.paragraphs[3].index, 3);
    assert_eq!(book.paragraphs[2].chapter, Some(2));
    assert!(ids(&book.paragraphs[2].concepts).contains(&concept_id("clock")));

    // Grep check: no run of 3 consecutive words from the book appears in any stored file,
    // and no single word of 4+ letters appears in the encoded or spool files.
    let read_all = |dir: &Path| -> String {
        let mut bytes = Vec::new();
        for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
            if entry.path().is_file() {
                bytes.extend(fs::read(entry.path()).unwrap());
            }
        }
        String::from_utf8_lossy(&bytes).to_lowercase()
    };
    let everything = [&paths.root, &paths.encoded_dir, &paths.spool_dir].map(|d| read_all(d)).concat();
    let book_files = read_all(&paths.encoded_dir) + &read_all(&paths.spool_dir);
    for text in [SEA_A, SEA_B, CLOCK_C, CLOCK_D] {
        let words: Vec<String> =
            text.split(|c: char| !c.is_alphabetic()).filter(|w| !w.is_empty()).map(str::to_lowercase).collect();
        for window in words.windows(3) {
            assert!(!everything.contains(&window.join(" ")), "stored files contain {window:?}");
        }
        for w in words.iter().filter(|w| w.len() >= 4) {
            assert!(!book_files.contains(w.as_str()), "encoded files contain book word {w:?}");
        }
    }

    // Running again is a no-op.
    let again = encode_pending(&paths, &mut manifest, &mut memory, usize::MAX, || false).unwrap();
    assert_eq!(again.books, 0);
}
