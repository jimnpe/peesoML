//! Phase 3 end to end on synthetic books whose paragraphs follow a fixed cycle of topics:
//! the neuron memory must learn the cycle and beat the baselines on held-out books, stay under
//! its neuron cap, choose its carryover weight on dev books, and write only its own overlay
//! files, never touching the concept image.

use std::fs;

use hdc_math::HyperVector10k;
use storage_mmap::{HdcMmap, NodeMeta, RESTING_SALIENCE_Q16, ReadOnlyBase, SUPERBLOCK_FLAG_READ_ONLY_BASE, write_hdc_file_with_flags};
use wonder::ConceptMemory;
use wonder::encode::memory::DEFAULT_FUZZY_THRESHOLD;
use wonder::encode::store::{EncodedBook, EncodedParagraph, write_encoded};
use wonder::eval::is_held_out;
use wonder::sequence::neurons::Frozen;
use wonder::sequence::train::read_carry;
use wonder::sequence::reservoir::Reservoir;
use wonder::sequence::train::{LearnOptions, LearnPaths, learn};

const STATES: u64 = 8;
const PER_STATE: u64 = 3;
const NOISE: u64 = 100;

fn rng(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB) ^ (z >> 31)
}

#[test]
fn learns_a_topic_cycle_and_beats_both_baselines() {
    let root = std::env::temp_dir().join("peesoml_golden_wonder_learn");
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(root.join("data/encoded")).unwrap();

    // Concepts 1..=24 belong to the 8 cycle states; 25..=124 are noise.
    let n = (STATES * PER_STATE + NOISE) as usize;
    let vectors: Vec<HyperVector10k> = (0..n as u64).map(|i| HyperVector10k::from_seed(777 + i)).collect();
    let metas: Vec<NodeMeta> = (0..n)
        .map(|i| NodeMeta {
            concept_id: i as u64 + 1,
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
    let image = root.join("base.hdc");
    write_hdc_file_with_flags(&image, SUPERBLOCK_FLAG_READ_ONLY_BASE, &vectors, &metas, &[]).unwrap();
    let image_before = fs::read(&image).unwrap();

    let encoded = root.join("data/encoded");
    let mut state = 5u64;
    for book_id in 1..=40u32 {
        let start = rng(&mut state) % STATES;
        let paragraphs = (0..40u32)
            .map(|i| {
                let s = (start + u64::from(i)) % STATES;
                let mut concepts: Vec<(u64, u16)> = (1..=PER_STATE).map(|k| (s * PER_STATE + k, 1)).collect();
                concepts.push((STATES * PER_STATE + 1 + rng(&mut state) % NOISE, 1));
                concepts.sort_unstable();
                concepts.dedup_by_key(|c| c.0);
                EncodedParagraph { index: i, chapter: None, concepts }
            })
            .collect();
        write_encoded(&encoded, &EncodedBook { book_id, paragraphs }).unwrap();
    }

    let memory = ConceptMemory::open(&[image.as_path()], DEFAULT_FUZZY_THRESHOLD).unwrap();
    let paths = LearnPaths::new(&root.join("data"));
    let opts = LearnOptions { held_out_percent: 25, top_k: 3, checkpoint_books: 5, reservoir_capacity: 64, ..LearnOptions::default() };
    let mut carry_logged = false;
    let report = learn(&memory, &encoded, &paths, &opts, |_| {}, |_| carry_logged = true).unwrap();

    assert!(carry_logged && !report.dev_books.is_empty() && !report.held_out_books.is_empty());
    assert_eq!(report.train_books + report.dev_books.len() + report.held_out_books.len(), 40);
    let get = |name: &str| report.summary.iter().find(|p| p.name == name).unwrap();
    let (model, frequent) = (get("model"), get("most_frequent"));
    for base in ["random", "most_frequent", "repeat_previous"] {
        let d = get(base).model_minus;
        assert!(d.mean > 2.0 * d.se, "model vs {base}: {d:?}");
    }
    assert!(model.recall.mean > 0.5, "model recall {:?}", model.recall);
    assert!(model.recall.mean > frequent.recall.mean + 0.3);
    assert!(model.new_recall.mean > 0.5, "new-concept recall {:?}", model.new_recall);
    assert_eq!(get("repeat_previous").new_recall.mean, 0.0);
    // 124 concepts seen: at most 5% of them (6) neurons, ever.
    assert!(report.neuron_cap <= 6 && report.neurons_peak <= report.neuron_cap, "{report:?}");
    assert!(report.peak_rss_mb < 1024.0);

    // Only its own files were written; the concept image is byte-for-byte unchanged.
    assert_eq!(fs::read(&image).unwrap(), image_before);
    assert!(HdcMmap::open(&paths.overlay).is_ok());
    assert_eq!(Frozen::load(&paths.overlay).unwrap().memories.len(), report.neurons);
    let (wn, wc) = read_carry(&paths.carry).unwrap();
    assert!((0.0..=1.0).contains(&wn) && (0.0..=1.0).contains(&wc));
    let reservoir = Reservoir::load(&paths.replay).unwrap();
    assert_eq!(reservoir.entries.len(), 64);
    assert!(reservoir.entries.iter().all(|e| !is_held_out(e.book, opts.seed, opts.held_out_percent)));
    let errors = fs::read_to_string(&paths.errors_log).unwrap();
    assert!(errors.lines().count() > 1 && errors.starts_with("books\tpairs\tconcept"));
    let log = fs::read_to_string(&paths.learn_log).unwrap();
    assert_eq!(log.lines().count(), 1 + report.checkpoints.len());
}
