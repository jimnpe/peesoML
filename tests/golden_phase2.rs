use std::path::PathBuf;

use codec_lang::seed::SeedGraphSpec;
use peeso_cli::teach::personal_lang_path;
use peeso_cli::{Feedback, PeesoSession, compile_base};
use storage_mmap::{
    HdcMmap, RESTING_SALIENCE_Q16, ReadOnlyBase, SUPERBLOCK_FLAG_READ_ONLY_BASE,
};

#[test]
fn golden_phase2_compile_base_and_feedback_ltp_ltd() {
    let seed_path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data/common_sense_seed.toml");
    let temp_dir = std::env::temp_dir();
    let base_path = temp_dir.join("peesoml_golden_phase2_base.hdc");
    let personal_path = temp_dir.join("peesoml_golden_phase2_personal.hdc");
    let _ = std::fs::remove_file(&base_path);
    let _ = std::fs::remove_file(&personal_path);
    let _ = std::fs::remove_file(personal_lang_path(&personal_path));

    let triples = compile_base(&seed_path, &base_path).expect("compile-base failed");
    assert!(triples >= 40);

    let base_mmap = HdcMmap::open(&base_path).expect("open base.hdc");
    assert_eq!(base_mmap.superblock().flags, SUPERBLOCK_FLAG_READ_ONLY_BASE);
    assert_eq!(base_mmap.metas().len(), triples * 2);
    for meta in base_mmap.metas() {
        assert_eq!(meta.flags, ReadOnlyBase as u16);
        assert_eq!(meta.base_salience_q16, RESTING_SALIENCE_Q16);
        assert_eq!(meta.plasticity_flags, 0);
    }
    assert!(base_mmap.edges().iter().all(|e| e.plasticity_flags == 0));
    drop(base_mmap);

    let mut session = PeesoSession::open(&base_path, &personal_path, &seed_path, true).unwrap();
    let wifi_query = "why is my wifi dropping when the 24ghz microwave runs";
    let resp1 = session.query(wifi_query).expect("expected microwave_24ghz match");
    assert_eq!(resp1.concept_id, 30);
    let wifi_baseline = resp1.resonance;

    assert!(session.apply_feedback(Feedback::ThumbsUp).unwrap().unwrap() > 0.0);

    let mut reloaded = PeesoSession::open(&base_path, &personal_path, &seed_path, true).unwrap();
    let resp1_boosted = reloaded.query(wifi_query).expect("expected boosted match");
    assert!(resp1_boosted.resonance > wifi_baseline);

    let disk_query = "my disk is full and system froze";
    let resp2 = reloaded.query(disk_query).expect("expected full_disk match");
    assert_eq!(resp2.concept_id, 10);
    let disk_baseline = resp2.resonance;

    assert!(reloaded.apply_feedback(Feedback::ThumbsDown).unwrap().unwrap() < 0.0);
    assert!(!reloaded.kernel().hot.contains_concept(10));
    assert!(reloaded.query(disk_query).is_none());
    assert!(reloaded.concept_resonance(10) < disk_baseline);

    let trace = reloaded.kernel().trace_logs().join("\n");
    for expected in ["COLD_MATCH", "PROMOTE_WARM", "SPIKE", "PROMOTE_HOT", "PENALTY_LTD"] {
        assert!(trace.contains(expected), "missing {expected}");
    }

    let _ = std::fs::remove_file(&base_path);
    let _ = std::fs::remove_file(&personal_path);
    let _ = std::fs::remove_file(personal_lang_path(&personal_path));
}

#[test]
fn golden_phase2_warm_momentum_and_fuzzy_ngram_fallback() {
    let seed_path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data/common_sense_seed.toml");
    let temp_dir = std::env::temp_dir();
    let base_path = temp_dir.join("peesoml_golden_warm_base.hdc");
    let personal_path = temp_dir.join("peesoml_golden_warm_personal.hdc");
    let _ = std::fs::remove_file(&base_path);
    let _ = std::fs::remove_file(&personal_path);
    compile_base(&seed_path, &base_path).unwrap();

    // 1. Verify paraphrased query + typo query achieve >= 0.78 similarity and fire Hot.
    let spec = SeedGraphSpec::from_file(&seed_path).unwrap();
    let target_hv = spec.pack.concepts.get(&350).unwrap();
    let paraphrase_hv = spec.pack.encode_query("computer is running slow");
    let typo_hv = spec.pack.encode_query("computr is runnin slow");
    assert!(paraphrase_hv.similarity(target_hv) >= 0.78);
    assert!(typo_hv.similarity(target_hv) >= 0.78);

    let mut session = PeesoSession::open(&base_path, &personal_path, &seed_path, true).unwrap();
    let para_resp = session.query("computer is running slow").expect("paraphrase must fire Hot");
    assert_eq!(para_resp.concept_id, 350);

    // 2. Partial 1-token cue primes concept 30 into Warm (0.60..0.79), below 0.80 firing threshold.
    assert!(session.query("24ghz").is_none());
    assert!(!session.kernel().hot.contains_concept(30));
    let primed = session.concept_resonance(30);
    assert!((0.60..0.80).contains(&primed), "expected primed Warm in [0.60, 0.80), got {primed}");

    // Follow-up nudge with no Cold matches pushes primed Warm node over 0.80 into Hot!
    let nudge_resp = session.query("can you help me").expect("follow-up nudge must promote Warm to Hot");
    assert_eq!(nudge_resp.concept_id, 30);
    assert!(session.kernel().hot.contains_concept(30));
    assert!(session.kernel().trace_logs().join("\n").contains("WARM_MOMENTUM"));

    let _ = std::fs::remove_file(&base_path);
    let _ = std::fs::remove_file(&personal_path);
}

#[test]
fn golden_phase2_teach_on_the_fly_personal_concept() {
    let seed_path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data/common_sense_seed.toml");
    let temp_dir = std::env::temp_dir();
    let base_path = temp_dir.join("peesoml_golden_teach_base.hdc");
    let personal_path = temp_dir.join("peesoml_golden_teach_personal.hdc");
    let _ = std::fs::remove_file(&base_path);
    let _ = std::fs::remove_file(&personal_path);
    let _ = std::fs::remove_file(personal_lang_path(&personal_path));
    compile_base(&seed_path, &base_path).unwrap();

    let mut session = PeesoSession::open(&base_path, &personal_path, &seed_path, true).unwrap();
    assert!(session.query("my bank declined my card").is_none());

    let taught = session
        .teach("/teach bank_declined_card -> call_issuer_unlock: Contact your bank to clear the fraud hold.")
        .expect("teach succeeded");
    assert!(taught.text.contains("bank_declined_card -> call_issuer_unlock"));
    drop(session);

    // Reload from disk and test exact + typo phrasing via personal.hdc + personal.hdc.lang.
    let mut reloaded = PeesoSession::open(&base_path, &personal_path, &seed_path, true).unwrap();
    let exact = reloaded.query("my bank declined my card").expect("taught rule fires");
    assert_eq!(exact.concept_id, taught.concept_id);
    assert!(exact.text.contains("Contact your bank to clear the fraud hold."));

    let typo = reloaded.query("my bank declind my card").expect("typo matches taught rule via n-gram fallback");
    assert_eq!(typo.concept_id, taught.concept_id);

    let _ = std::fs::remove_file(&base_path);
    let _ = std::fs::remove_file(&personal_path);
    let _ = std::fs::remove_file(personal_lang_path(&personal_path));
}
