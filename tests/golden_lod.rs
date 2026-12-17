use std::path::PathBuf;

use peeso_cli::{PeesoSession, compile_base, compile_lod, hash_uri};
use storage_mmap::{
    HdcMmap, RESTING_SALIENCE_Q16, ReadOnlyBase, SUPERBLOCK_FLAG_READ_ONLY_BASE,
};

#[test]
fn golden_lod_streaming_compile_filter_and_cross_domain_retrieval() {
    let seed_path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data/common_sense_seed.toml");
    let root = std::env::temp_dir().join("peesoml_golden_lod_fixture");
    let rdf_dir = root.join("rdf_dumps");
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&rdf_dir).expect("create fixture dir");

    // 1. Multi-domain lod-data.json catalog including one "user-generated" dataset to exclude.
    let catalog_path = root.join("lod-data.json");
    let catalog_json = r#"{
  "physics-kb": { "domain": "publications", "file": "physics.nt" },
  "systems-kb": { "domain": "technology", "file": "systems.nt" },
  "noisy-wiki": { "domain": "user-generated", "file": "user_gen.nt" }
}"#;
    std::fs::write(&catalog_path, catalog_json).expect("write catalog");

    let physics_nt = r#"
# Physics domain N-Triples
<http://lod.example.org/physics/DielectricHeating24GHz> <http://www.w3.org/1999/02/22-rdf-syntax-ns#type> <http://lod.example.org/class/ThermalPhenomenon> .
<http://lod.example.org/physics/DielectricHeating24GHz> <http://www.w3.org/2000/01/rdf-schema#subClassOf> <http://lod.example.org/class/RfEnergyLoss> .
<http://lod.example.org/physics/DielectricHeating24GHz> <http://www.w3.org/2000/01/rdf-schema#label> "Dielectric Heating 24GHz"@en .
<http://lod.example.org/physics/DielectricHeating24GHz> <http://www.w3.org/2002/07/owl#sameAs> <http://lod.example.org/net/IsmBandCongestion> .
<http://lod.example.org/physics/DielectricHeating24GHz> <http://www.w3.org/2002/07/owl#disjointWith> <http://lod.example.org/class/FiberOpticLink> .
"#;
    let systems_nt = r#"
<http://lod.example.org/net/IsmBandCongestion> <http://www.w3.org/2004/02/skos/core#broader> <http://lod.example.org/net/WirelessInterference> .
<http://lod.example.org/net/IsmBandCongestion> <http://www.w3.org/2000/01/rdf-schema#label> "ISM Band Congestion"@en .
"#;
    let user_gen_nt = r#"
<http://lod.example.org/user/FakeRumor> <http://www.w3.org/1999/02/22-rdf-syntax-ns#type> <http://lod.example.org/user/SpamClaim> .
<http://lod.example.org/user/FakeRumor> <http://www.w3.org/2000/01/rdf-schema#label> "Fake Rumor"@en .
"#;
    std::fs::write(rdf_dir.join("physics.nt"), physics_nt).expect("write physics.nt");
    std::fs::write(rdf_dir.join("systems.nt"), systems_nt).expect("write systems.nt");
    std::fs::write(rdf_dir.join("user_gen.nt"), user_gen_nt).expect("write user_gen.nt");

    // 2. Compile LOD into lod_base.hdc via streaming BufRead parser.
    let lod_hdc = root.join("lod_base.hdc");
    let stats = compile_lod(&catalog_path, &rdf_dir, &lod_hdc, 1_000_000).expect("compile_lod");
    assert_eq!(stats.datasets_loaded, 2);
    assert_eq!(stats.datasets_filtered, 1);
    assert!(stats.nodes >= 7);
    assert!(stats.edges >= 8);

    // 3. Verify zero-copy ReadOnlyBase .hdc invariants and user-generated exclusion.
    let lod_mmap = HdcMmap::open(&lod_hdc).expect("mmap lod_base.hdc");
    assert_eq!(lod_mmap.superblock().flags, SUPERBLOCK_FLAG_READ_ONLY_BASE);
    for meta in lod_mmap.metas() {
        assert_eq!(meta.flags, ReadOnlyBase as u16);
        assert_eq!(meta.base_salience_q16, RESTING_SALIENCE_Q16);
        assert_eq!(meta.plasticity_flags, 0);
    }
    assert!(lod_mmap.edges().iter().all(|e| e.plasticity_flags == 0));
    assert!(lod_mmap.edges().iter().any(|e| e.weight_q15 > 0));
    assert!(lod_mmap.edges().iter().any(|e| e.weight_q15 < 0));

    let fake_id = hash_uri("http://lod.example.org/user/FakeRumor");
    assert!(
        !lod_mmap.metas().iter().any(|m| m.concept_id == fake_id),
        "user-generated dataset entity must be excluded"
    );
    drop(lod_mmap);

    // 4. Compose common_sense.hdc + lod_base.hdc + personal.hdc in PeesoSession.
    let base_hdc = root.join("common_sense.hdc");
    let personal_hdc = root.join("personal.hdc");
    compile_base(&seed_path, &base_hdc).expect("compile_base");

    let mut session = PeesoSession::open_with_lod(
        &base_hdc,
        Some(&lod_hdc),
        &personal_hdc,
        &seed_path,
        true,
    )
    .expect("open composed session");

    // Verify Common-Sense graph still resolves seamlessly.
    let cs_resp = session
        .query("my disk is full and system froze")
        .expect("common-sense match");
    assert_eq!(cs_resp.concept_id, 10);
    assert!(cs_resp.text.contains("full_disk -> system_freeze"));

    // Verify cross-domain LOD label + owl:sameAs propagation promotes both domains to Hot.
    let lod_resp = session
        .query("dielectric heating 24ghz")
        .expect("LOD label query match");
    assert!(lod_resp.text.contains("DielectricHeating24GHz"));

    let physics_id = hash_uri("http://lod.example.org/physics/DielectricHeating24GHz");
    let net_id = hash_uri("http://lod.example.org/net/IsmBandCongestion");
    assert!(
        session.kernel().hot.contains_concept(physics_id),
        "physics LOD node must promote to Hot"
    );
    assert!(
        session.kernel().hot.contains_concept(net_id),
        "cross-domain owl:sameAs target IsmBandCongestion must promote to Hot"
    );

    let _ = std::fs::remove_dir_all(&root);
}
