use std::path::PathBuf;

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

    // 1. Compile data/common_sense_seed.toml -> base.hdc
    let triples = compile_base(&seed_path, &base_path).expect("compile-base failed");
    assert!(triples >= 40, "expected >= 40 seed triples, got {triples}");

    // Verify ReadOnlyBase flags, 0.10 resting salience floor, and frozen base synapses.
    let base_mmap = HdcMmap::open(&base_path).expect("open base.hdc");
    assert_eq!(
        base_mmap.superblock().flags,
        SUPERBLOCK_FLAG_READ_ONLY_BASE
    );
    assert_eq!(base_mmap.metas().len(), triples * 2);
    for meta in base_mmap.metas() {
        assert_eq!(meta.flags, ReadOnlyBase as u16);
        assert_eq!(meta.base_salience_q16, RESTING_SALIENCE_Q16);
        assert_eq!(meta.plasticity_flags, 0);
    }
    for edge in base_mmap.edges() {
        assert_eq!(edge.plasticity_flags, 0);
    }
    drop(base_mmap);

    // 2. Open PeesoSession with --trace and query Day-1 Wi-Fi interference problem.
    let mut session =
        PeesoSession::open(&base_path, &personal_path, &seed_path, true).expect("open session");

    let wifi_query = "why is my wifi dropping when the 24ghz microwave runs";
    let resp1 = session
        .query(wifi_query)
        .expect("expected microwave_24ghz -> wifi_drop match");
    assert_eq!(resp1.concept_id, 30);
    assert!(resp1.text.contains("microwave_24ghz -> wifi_drop"));
    let wifi_baseline = resp1.resonance;

    // 3. Feedback 1 (Thumbs Up): fires dopamine LTP reward and persists bridge in personal.hdc.
    let new_weight = session
        .apply_feedback(Feedback::ThumbsUp)
        .expect("persist personal.hdc")
        .expect("updated bridge weight");
    assert!(new_weight > 0.0);

    // Reload from disk to verify personal.hdc plastic persistence increases resonance.
    let mut reloaded =
        PeesoSession::open(&base_path, &personal_path, &seed_path, true).expect("reload session");
    let resp1_boosted = reloaded
        .query(wifi_query)
        .expect("expected boosted microwave_24ghz match");
    assert_eq!(resp1_boosted.concept_id, 30);
    assert!(
        resp1_boosted.resonance > wifi_baseline,
        "expected boosted resonance > {wifi_baseline}, got {}",
        resp1_boosted.resonance
    );

    // 4. Query Day-1 full disk freeze problem and apply Feedback 0 (Thumbs Down).
    let disk_query = "my disk is full and system froze";
    let resp2 = reloaded
        .query(disk_query)
        .expect("expected full_disk -> system_freeze match");
    assert_eq!(resp2.concept_id, 10);
    assert!(resp2.text.contains("full_disk -> system_freeze"));
    let disk_baseline = resp2.resonance;

    let penalty_weight = reloaded
        .apply_feedback(Feedback::ThumbsDown)
        .expect("persist LTD penalty")
        .expect("penalty bridge weight");
    assert!(penalty_weight < 0.0);
    assert!(
        !reloaded.kernel().hot.contains_concept(10),
        "concept 10 must be evicted from Hot immediately after ThumbsDown"
    );

    // Re-querying must no longer misfire into Hot, and resonance must drop below baseline.
    let resp2_after = reloaded.query(disk_query);
    assert!(
        resp2_after.is_none(),
        "penalized concept must stay below firing threshold on next query"
    );
    let disk_suppressed = reloaded.concept_resonance(10);
    assert!(
        disk_suppressed < disk_baseline,
        "expected suppressed resonance < {disk_baseline}, got {disk_suppressed}"
    );

    let trace = reloaded.kernel().trace_logs().join("\n");
    for expected in ["COLD_MATCH", "PROMOTE_WARM", "SPIKE", "PROMOTE_HOT", "PENALTY_LTD"] {
        assert!(
            trace.contains(expected),
            "trace log missing `{expected}`:\n{trace}"
        );
    }

    let _ = std::fs::remove_file(&base_path);
    let _ = std::fs::remove_file(&personal_path);
}
