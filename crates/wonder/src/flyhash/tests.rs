use super::config::FlyFile;
use super::index::FlyIndex;
use super::vectors::{FlyVectors, brute_nearest};
use super::words::{FlyWords, trigram_input};
use super::*;

#[test]
fn projection_is_seeded_stored_and_reloaded() {
    let cfg = FlyConfig { expansion: 4, active_percent: 5.0, inputs: 6, seed: 7 };
    let a = Projection::new(cfg, 256);
    assert_eq!(a, Projection::new(cfg, 256));
    assert_ne!(a, Projection::new(FlyConfig { seed: 8, ..cfg }, 256));
    assert_eq!((a.outputs(), a.active()), (1024, 51));
    let dir = std::env::temp_dir().join(format!("flyproj-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("p.flyproj");
    a.save(&path).unwrap();
    assert_eq!(Projection::load(&path).unwrap(), a);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn winner_take_all_keeps_exactly_k_units() {
    let p = Projection::new(FlyConfig { expansion: 2, ..FlyConfig::default() }, BITS_FOR_TEST);
    let hv = HyperVector10k::from_seed(3);
    let code = p.code_bits(&hv);
    assert_eq!(code.len(), p.active());
    assert!(code.windows(2).all(|w| w[0] < w[1]));
    assert_eq!(code, p.code_bits(&hv));
}

const BITS_FOR_TEST: usize = vectors::BITS;

#[test]
fn similar_words_share_units_and_strangers_do_not() {
    let p = Projection::new(FlyConfig::default(), 1024);
    let code = |w: &str| p.code_sparse(&trigram_input(w, 1024));
    let shared = |a: &[u32], b: &[u32]| a.iter().filter(|u| b.binary_search(u).is_ok()).count();
    let (pend, typo, other) = (code("pendulum"), code("pendullum"), code("teacup"));
    assert!(shared(&pend, &typo) > 3 * shared(&pend, &other));
    let keys: Vec<String> = ["pendulum", "lighthouse", "winter", "harbour", "teacup"].iter().map(|s| s.to_string()).collect();
    let fly = FlyWords::build(&FlyFile::default(), &keys);
    assert_eq!(fly.candidates("pendullum").first(), Some(&0));
    assert_eq!(fly.candidates("lighthouses").first(), Some(&1));
}

#[test]
fn index_round_trips_and_finds_near_duplicates() {
    let base: Vec<HyperVector10k> = (0..200).map(HyperVector10k::from_seed).collect();
    let refs: Vec<&HyperVector10k> = base.iter().collect();
    let cfg = FlyConfig { expansion: 2, active_percent: 1.0, ..FlyConfig::default() };
    let fly = FlyVectors::build(Projection::new(cfg, vectors::BITS), &refs, 20);
    // A query close to item 42 (10% of bits flipped).
    let mut q = base[42];
    for w in 0..16 {
        q.0[w * 10] ^= u64::MAX;
    }
    assert_eq!(fly.nearest(&q, |i| refs[i as usize], 1)[0].0, 42);
    assert_eq!(brute_nearest(&q, &refs, 1)[0].0, 42);
    let dir = std::env::temp_dir().join(format!("flyidx-{}", std::process::id()));
    let path = dir.join("i.flyidx");
    fly.index.save(&path).unwrap();
    assert_eq!(FlyIndex::load(&path).unwrap(), fly.index);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn config_file_parses_both_setups() {
    let f = FlyFile::parse("# c\nwords.expansion = 40\nwords.trigram_inputs = 256\nvectors.active_percent = 0.5\nvectors.shortlist = 100\n").unwrap();
    assert_eq!((f.words.expansion, f.word_inputs, f.vectors.active_percent, f.vector_shortlist), (40, 256, 0.5, 100));
    assert_eq!(f.vectors.expansion, 20);
    assert!(FlyFile::parse("words.bogus = 1").is_err());
}
