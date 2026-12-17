use std::io::Write;
use std::path::{Path, PathBuf};

use flate2::Compression;
use flate2::write::GzEncoder;
use peeso_cli::{ConceptNetOptions, PeesoSession, compile_base, compile_conceptnet, compile_lod, hash_uri};
use storage_mmap::{HdcMmap, RESTING_SALIENCE_Q16, ReadOnlyBase, SUPERBLOCK_FLAG_READ_ONLY_BASE};

/// ConceptNet 5.7 assertion rows: `edge_uri \t relation \t start \t end \t meta_json`.
/// Rows 1-5 pass every filter; rows 6-10 are rejected by weight, language, or relation.
const FIXTURE_TSV: &str = concat!(
    "/a/[/r/IsA/,/c/en/bank_card/n/,/c/en/payment_card/n/]\t/r/IsA\t/c/en/bank_card/n\t/c/en/payment_card/n\t{\"dataset\": \"/d/conceptnet/4/en\", \"sources\": [{\"contributor\": \"/s/contributor/omcs\"}], \"surfaceText\": \"[[a bank card]] is a type of [[payment card]]\", \"weight\": 2.0}\n",
    "/a/[/r/UsedFor/,/c/en/bank_card/n/,/c/en/withdraw_money/v/]\t/r/UsedFor\t/c/en/bank_card/n\t/c/en/withdraw_money/v\t{\"dataset\": \"/d/conceptnet/4/en\", \"surfaceText\": \"You can use [[a bank card]] to [[withdraw money]]\", \"weight\": 3.464}\n",
    "/a/[/r/Antonym/,/c/en/rich/a/,/c/en/poor/a/]\t/r/Antonym\t/c/en/rich/a\t/c/en/poor/a\t{\"dataset\": \"/d/wiktionary/en\", \"surfaceText\": \"[[rich]] is the opposite of [[poor]]\", \"weight\": 2.5}\n",
    "/a/[/r/RelatedTo/,/c/en/rich/,/c/en/wealth/]\t/r/RelatedTo\t/c/en/rich\t/c/en/wealth\t{\"dataset\": \"/d/verbosity\", \"weight\": 2.0}\n",
    "/a/[/r/DistinctFrom/,/c/en/wealth/n/,/c/en/poverty/n/]\t/r/DistinctFrom\t/c/en/wealth/n\t/c/en/poverty/n\t{\"dataset\": \"/d/conceptnet/4/en\", \"weight\": 1.5}\n",
    "/a/[/r/IsA/,/c/en/bank_card/n/,/c/en/plastic_object/n/]\t/r/IsA\t/c/en/bank_card/n\t/c/en/plastic_object/n\t{\"surfaceText\": \"[[a bank card]] is [[plastic]]\", \"weight\": 0.5}\n",
    "/a/[/r/Causes/,/c/en/rain/,/c/en/wet_street/]\t/r/Causes\t/c/en/rain\t/c/en/wet_street\t{\"weight\": 1.0}\n",
    "/a/[/r/Synonym/,/c/fr/carte_bancaire/n/,/c/en/bank_card/n/]\t/r/Synonym\t/c/fr/carte_bancaire/n\t/c/en/bank_card/n\t{\"dataset\": \"/d/wiktionary/fr\", \"weight\": 2.0}\n",
    "/a/[/r/HasContext/,/c/en/bank_card/n/,/c/en/wallet/n/]\t/r/HasContext\t/c/en/bank_card/n\t/c/en/wallet/n\t{\"weight\": 4.0}\n",
    "/a/[/r/ExternalURL/,/c/en/rich/,http://dbpedia.org/resource/Wealth]\t/r/ExternalURL\t/c/en/rich\thttp://dbpedia.org/resource/Wealth\t{\"weight\": 1.0}\n",
);

fn cid(term: &str) -> u64 {
    hash_uri(&format!("/c/en/{term}"))
}

fn write_gz_fixture(path: &Path) {
    let mut enc = GzEncoder::new(std::fs::File::create(path).expect("create fixture"), Compression::default());
    enc.write_all(FIXTURE_TSV.as_bytes()).expect("gzip fixture");
    enc.finish().expect("finish gzip");
}

#[test]
fn golden_conceptnet_streaming_gz_compile_inhibition_and_recall() {
    let repo = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let seed_path = repo.join("data/common_sense_seed.toml");
    let root = std::env::temp_dir().join("peesoml_golden_conceptnet_fixture");
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("create fixture dir");

    // 1. Stream the gzipped TSV straight into conceptnet.hdc + conceptnet.hdc.lang.
    let input = root.join("conceptnet-assertions-sample.csv.gz");
    write_gz_fixture(&input);
    let cn_hdc = root.join("conceptnet.hdc");
    let stats = compile_conceptnet(&input, &cn_hdc, &ConceptNetOptions::default()).expect("compile");
    assert_eq!(stats.lines_read, 10);
    assert_eq!(stats.assertions_kept, 5, "weight / lang / relation filters");
    assert_eq!(stats.nodes, 7);
    assert_eq!(stats.edges, 8, "IsA + UsedFor + 3 symmetric pairs");
    assert_eq!(stats.inhibitory_edges, 4, "Antonym + DistinctFrom in both directions");

    // 2. ReadOnlyBase invariants, filtered concepts absent, antonyms wired as inhibitory synapses.
    let mmap = HdcMmap::open(&cn_hdc).expect("mmap conceptnet.hdc");
    assert_eq!(mmap.superblock().flags, SUPERBLOCK_FLAG_READ_ONLY_BASE);
    for meta in mmap.metas() {
        assert_eq!(meta.flags, ReadOnlyBase as u16);
        assert_eq!(meta.base_salience_q16, RESTING_SALIENCE_Q16);
        assert_eq!(meta.plasticity_flags, 0);
    }
    // Base edges are never plastic; format v2 records each edge's ConceptNet relation.
    assert!(mmap.edges().iter().all(|e| !e.is_plastic() && e.relation() != storage_mmap::Relation::Untyped));
    for filtered in ["plastic_object", "wet_street", "rain", "wallet", "carte_bancaire"] {
        assert!(!mmap.metas().iter().any(|m| m.concept_id == cid(filtered)), "{filtered} must be filtered");
    }
    let idx_of = |term: &str| mmap.metas().iter().position(|m| m.concept_id == cid(term)).expect(term);
    let weight = |from: &str, to: &str| {
        let target = idx_of(to) as u32;
        mmap.edges_for_node(idx_of(from)).iter().find(|e| e.target_idx == target).map(|e| e.weight_q15)
    };
    assert!(weight("rich", "poor").expect("rich -> poor") < 0);
    assert!(weight("poor", "rich").expect("poor -> rich") < 0);
    assert!(weight("wealth", "poverty").expect("wealth -> poverty") < 0);
    let used_for = weight("bank_card", "withdraw_money").expect("UsedFor edge");
    let is_a = weight("bank_card", "payment_card").expect("IsA edge");
    assert!(used_for > is_a && is_a > 0, "excitatory weight scales with assertion weight");
    drop(mmap);

    let lang = std::fs::read_to_string(root.join("conceptnet.hdc.lang")).expect("sidecar");
    assert!(lang.contains("bank card: a bank card is a type of payment card"));
    assert!(lang.contains("rich: rich is the opposite of poor"));
    // Exact names, one per node, without relation or surface text.
    let names = std::fs::read_to_string(root.join("conceptnet.hdc.names")).expect("names sidecar");
    assert!(names.lines().any(|l| l.ends_with("\tbank card")));
    assert!(names.lines().all(|l| l.split('\t').count() == 2 && !l.contains("Synonym") && !l.contains(':')));

    // 3. --max-nodes caps the graph while streaming.
    let capped = compile_conceptnet(&input, &root.join("capped.hdc"), &ConceptNetOptions {
        max_nodes: 3, ..ConceptNetOptions::default()
    }).expect("capped compile");
    assert_eq!(capped.nodes, 3);
    assert!(capped.dropped_by_node_cap > 0);

    // 4. Compose common_sense.hdc + lod_base.hdc + conceptnet.hdc + personal.hdc (multiple --lod).
    let base_hdc = root.join("common_sense.hdc");
    compile_base(&seed_path, &base_hdc).expect("compile_base");
    let lod_hdc = compile_tiny_lod(&root);
    let lods = [lod_hdc.as_path(), cn_hdc.as_path()];
    let personal = root.join("personal.hdc");
    let mut session = PeesoSession::open_with_lods(&base_hdc, &lods, &personal, &seed_path, true)
        .expect("open composed session");
    assert_eq!(session.lod_mmaps().len(), 2);

    let cs = session.query("my disk is full and system froze").expect("common-sense recall");
    assert_eq!(cs.concept_id, 10);

    let bank = session.query("bank card").expect("ConceptNet recall");
    assert_eq!(bank.concept_id, cid("bank_card"));
    assert!(bank.text.contains("[ConceptNet] bank card: a bank card is a type of payment card"));
    let fuzzy = session.query("bank crd").expect("fuzzy n-gram recall");
    assert_eq!(fuzzy.concept_id, cid("bank_card"));

    let lod = session.query("ism band congestion").expect("LOD recall alongside ConceptNet");
    assert!(lod.text.contains("ISM Band Congestion"));

    // 5. Antonym inhibition: "rich" fires, primes "wealth" above rest, and hyperpolarizes "poor".
    let rich = session.query("rich").expect("rich recall");
    assert_eq!(rich.concept_id, cid("rich"));
    assert!(rich.text.contains("rich is the opposite of poor"));
    let kernel = session.kernel();
    let wealth = kernel.warm_potential(cid("wealth")).expect("wealth reached Warm");
    let poor = kernel.warm_potential(cid("poor")).expect("poor reached Warm");
    assert!(wealth > 0.10, "RelatedTo must excite wealth above resting potential, got {wealth}");
    assert!(poor < 0.10, "Antonym must push poor below resting potential, got {poor}");
    assert!(!kernel.hot.contains_concept(cid("poor")), "inhibited antonym must not reach Hot");

    let _ = std::fs::remove_dir_all(&root);
}

fn compile_tiny_lod(root: &Path) -> PathBuf {
    let rdf_dir = root.join("rdf_dumps");
    std::fs::create_dir_all(&rdf_dir).expect("rdf dir");
    let catalog = root.join("lod-data.json");
    std::fs::write(&catalog, r#"{ "net-kb": { "domain": "technology", "file": "net.nt" } }"#).expect("catalog");
    std::fs::write(
        rdf_dir.join("net.nt"),
        "<http://lod.example.org/net/IsmBandCongestion> <http://www.w3.org/2000/01/rdf-schema#label> \"ISM Band Congestion\"@en .\n",
    )
    .expect("net.nt");
    let out = root.join("lod_base.hdc");
    compile_lod(&catalog, &rdf_dir, &out, 1_000).expect("compile_lod");
    out
}
