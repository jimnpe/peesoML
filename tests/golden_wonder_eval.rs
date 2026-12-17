//! Synthetic end-to-end check of the evaluation and of random indexing: paragraphs on the
//! same topic share few literal concepts, so only graph-aware vectors can group them.

use std::fs;

use codec_lang::semantic::{IndexingConfig, random_index};
use hdc_math::HyperVector10k;
use storage_mmap::{NodeMeta, Relation, RESTING_SALIENCE_Q16, ReadOnlyBase, SUPERBLOCK_FLAG_READ_ONLY_BASE, SynapseEdge, write_hdc_file_with_flags};
use wonder::encode::memory::DEFAULT_FUZZY_THRESHOLD;
use wonder::encode::store::{EncodedBook, EncodedParagraph, write_encoded};
use wonder::eval::report::{EvalOptions, Family, compare, format_report};
use wonder::fetch::manifest::{BookStatus, Manifest, ManifestRecord};
use wonder::eval::subjects::{SubjectSample, evaluate_subjects};
use wonder::{ConceptMemory, DataPaths, VectorConfig, VectorKind};

const TOPICS: u64 = 60;
const LEAVES: u64 = 300;

fn rng(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB) ^ (z >> 31)
}

#[test]
fn indexed_vectors_beat_atomic_on_same_chapter_detection() {
    let root = std::env::temp_dir().join("peesoml_golden_wonder_eval");
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();

    // Node t is topic hub t; leaves of topic t are TOPICS + t*LEAVES + k, each linked to its hub.
    let n = (TOPICS + TOPICS * LEAVES) as usize;
    let ids: Vec<HyperVector10k> = (0..n as u64).map(|i| HyperVector10k::from_seed(10_000 + i)).collect();
    let mut edges = Vec::new();
    let mut metas = Vec::new();
    let mut per_node: Vec<Vec<SynapseEdge>> = vec![Vec::new(); n];
    for t in 0..TOPICS {
        for k in 0..LEAVES {
            let leaf = (TOPICS + t * LEAVES + k) as usize;
            let edge = |target: u64, rel| {
                SynapseEdge { target_idx: target as u32, weight_q15: 20_000, delay_ticks: 1, plasticity_flags: 0 }.with_relation(rel)
            };
            per_node[leaf].push(edge(t, Relation::AtLocation));
            // Off-topic causal link of equal strength: typed weights halve it, untyped do not.
            per_node[leaf].push(edge((t + 1 + k % (TOPICS - 1)) % TOPICS, Relation::Causes));
        }
    }
    for (i, list) in per_node.iter().enumerate() {
        let start = edges.len() as u32;
        edges.extend_from_slice(list);
        metas.push(NodeMeta {
            concept_id: i as u64 + 1,
            edge_start: start,
            edge_len: list.len() as u16,
            flags: ReadOnlyBase as u16,
            base_potential: 0.1,
            base_salience_q16: RESTING_SALIENCE_Q16,
            plasticity_flags: 0,
            tag: 0,
            last_spike_tick: 0,
        });
    }
    let atomic_path = root.join("graph.hdc");
    let indexed_path = root.join("graph.indexed.hdc");
    write_hdc_file_with_flags(&atomic_path, SUPERBLOCK_FLAG_READ_ONLY_BASE, &ids, &metas, &edges).unwrap();
    // Neighbours outvote the concept's own ID, so the relation weights decide which neighbours win.
    let cfg = IndexingConfig { neighbour_weight: 4.0, ..IndexingConfig::default() };
    let indexed = random_index(&ids, |i| &per_node[i], &cfg);
    write_hdc_file_with_flags(&indexed_path, SUPERBLOCK_FLAG_READ_ONLY_BASE, &indexed, &metas, &edges).unwrap();
    let untyped_path = root.join("graph.untyped.indexed.hdc");
    let untyped = random_index(&ids, |i| &per_node[i], &cfg.untyped());
    write_hdc_file_with_flags(&untyped_path, SUPERBLOCK_FLAG_READ_ONLY_BASE, &untyped, &metas, &edges).unwrap();

    // 20 books x 3 chapters x 8 paragraphs; each chapter has its own topic (so "same topic"
    // means "same chapter"), and each paragraph mentions 3 random leaves of it.
    let paths = DataPaths::new(&root.join("data"));
    let mut manifest = Manifest::open(&paths.manifest).unwrap();
    let mut state = 1u64;
    for book_id in 1..=20u32 {
        let mut paragraphs = Vec::new();
        for chapter in 1..=3u32 {
            let topic = u64::from((book_id - 1) * 3 + chapter - 1);
            for _ in 0..8 {
                let mut concepts: Vec<(u64, u16)> =
                    (0..3).map(|_| (TOPICS + topic * LEAVES + rng(&mut state) % LEAVES + 1, 1)).collect();
                concepts.sort_unstable();
                concepts.dedup_by_key(|c| c.0);
                paragraphs.push(EncodedParagraph { index: paragraphs.len() as u32, chapter: Some(chapter), concepts });
            }
        }
        write_encoded(&paths.encoded_dir, &EncodedBook { book_id, paragraphs }).unwrap();
        manifest
            .append(ManifestRecord {
                id: book_id,
                status: BookStatus::Encoded,
                paragraphs: 24,
                chapters: 3,
                bytes: 0,
                unix_time: 0,
                title: format!("Synthetic {book_id}"),
                authors: String::new(),
                issued: String::new(),
                rights: String::new(),
            })
            .unwrap();
    }

    let atomic = ConceptMemory::open(&[atomic_path.as_path()], DEFAULT_FUZZY_THRESHOLD).unwrap();
    let mut with_indexed = ConceptMemory::open(&[atomic_path.as_path()], DEFAULT_FUZZY_THRESHOLD).unwrap();
    with_indexed.attach_indexed(&[indexed_path.as_path()]).unwrap();
    let mut with_untyped = ConceptMemory::open(&[atomic_path.as_path()], DEFAULT_FUZZY_THRESHOLD).unwrap();
    with_untyped.attach_indexed(&[untyped_path.as_path()]).unwrap();
    let families = [
        Family { label: "atomic".into(), memory: &atomic, kind: VectorKind::Atomic, encoded_dir: &paths.encoded_dir },
        Family { label: "indexed".into(), memory: &with_indexed, kind: VectorKind::Indexed, encoded_dir: &paths.encoded_dir },
        Family { label: "untyped".into(), memory: &with_untyped, kind: VectorKind::Indexed, encoded_dir: &paths.encoded_dir },
    ];
    let report = compare(&families, &EvalOptions::default(), None).unwrap();
    println!("{}", format_report(&report));
    assert!(report.splits[0].1 > 0 && report.splits[0].2 > 0);
    let row = |fam: &str, k: usize| report.rows.iter().find(|r| r.family == fam && r.neighbours == k && !r.idf).unwrap();
    let (a, x) = (&row("atomic", 0).held_out, &row("indexed", 0).held_out);
    assert!(x.gap > a.gap + 0.02, "indexed gap {:.4} vs atomic {:.4}", x.gap, a.gap);
    assert!(x.nn_accuracy > a.nn_accuracy + 0.2, "indexed NN {:.3} vs atomic {:.3}", x.nn_accuracy, a.nn_accuracy);
    assert_eq!(report.rows.iter().filter(|r| r.selected).count(), 3);
    // Typed relation weights are not worse than treating every edge alike.
    let u = &row("untyped", 0).held_out;
    assert!(x.gap >= u.gap - 0.005, "typed gap {:.4} vs untyped {:.4}", x.gap, u.gap);
    assert!(x.nn_accuracy >= u.nn_accuracy - 0.01, "typed NN {:.3} vs untyped {:.3}", x.nn_accuracy, u.nn_accuracy);

    // Topic by subject: books 1-4 share subject 0 and draw from topic 0; books 5-8 share
    // subject 1 and draw from topic 1. Different-book, same-subject pairs must look closer.
    let mut subject_samples = Vec::new();
    for book in 1..=8u32 {
        let subject = (book - 1) / 4;
        for _ in 0..6 {
            let mut concepts: Vec<(u64, u16)> =
                (0..3).map(|_| (TOPICS + u64::from(subject) * LEAVES + rng(&mut state) % LEAVES + 1, 1)).collect();
            concepts.sort_unstable();
            concepts.dedup_by_key(|c| c.0);
            subject_samples.push(SubjectSample { book, subjects: vec![subject], concepts });
        }
    }
    let cfg = VectorConfig { kind: VectorKind::Indexed, neighbours: 0, idf: None };
    let m = evaluate_subjects(&with_indexed, &subject_samples, &cfg);
    assert_eq!((m.books, m.books_sharing, m.paragraphs), (8, 8, 48));
    assert!(m.gap > 0.02, "subject gap {:.4}", m.gap);
    assert!(m.nn_accuracy > m.nn_chance + 0.3, "subject NN {:.3} vs chance {:.3}", m.nn_accuracy, m.nn_chance);

    // A mismatched indexed image is refused.
    let mut wrong = ConceptMemory::open(&[atomic_path.as_path()], DEFAULT_FUZZY_THRESHOLD).unwrap();
    write_hdc_file_with_flags(&root.join("bad.hdc"), SUPERBLOCK_FLAG_READ_ONLY_BASE, &ids[..5], &metas[..5], &[]).unwrap();
    assert!(wrong.attach_indexed(&[root.join("bad.hdc").as_path()]).is_err());
}
