use codec_lang::{LangRulePack, encode_concept_tokens};
use snn_kernel::SnnKernel;
use storage_mmap::{HdcMmap, NodeMeta, SynapseEdge, write_hdc_file};

#[test]
fn golden_phase1_spanish_rule_matches_cold_english_and_outputs_python() {
    let temp_dir = std::env::temp_dir();
    let hdc_path = temp_dir.join("peesoml_golden_phase1_cold.hdc");
    let lang_path = temp_dir.join("peesoml_golden_phase1_es.lang");

    // 1. Build Cold .hdc image on disk containing three English concepts.
    let v_filter_even = encode_concept_tokens(&["filter", "even", "list"]);
    let v_sum_array = encode_concept_tokens(&["sum", "number", "array"]);
    let v_rev_string = encode_concept_tokens(&["reverse", "text", "string"]);
    let vectors = [v_filter_even, v_sum_array, v_rev_string];

    let metas = [
        NodeMeta {
            concept_id: 101,
            edge_start: 0,
            edge_len: 1,
            flags: 1,
            base_potential: 0.0,
            base_salience_q16: 6_554,
            plasticity_flags: 0,
            tag: 1,
            last_spike_tick: 0,
        },
        NodeMeta {
            concept_id: 102,
            edge_start: 1,
            edge_len: 0,
            flags: 1,
            base_potential: 0.5,
            base_salience_q16: 6_554,
            plasticity_flags: 0,
            tag: 2,
            last_spike_tick: 0,
        },
        NodeMeta {
            concept_id: 103,
            edge_start: 1,
            edge_len: 0,
            flags: 1,
            base_potential: 0.0,
            base_salience_q16: 6_554,
            plasticity_flags: 0,
            tag: 3,
            last_spike_tick: 0,
        },
    ];

    // Associative edge 101 -> 102 (Q15 weight 24576 = 0.75) for STDP verification.
    let edges = [SynapseEdge {
        target_idx: 1,
        weight_q15: 24_576,
        delay_ticks: 1,
        plasticity_flags: 0,
    }];

    write_hdc_file(&hdc_path, &vectors, &metas, &edges).expect("write Cold .hdc image");
    let cold_mmap = HdcMmap::open(&hdc_path).expect("mmap Cold .hdc image");

    // 2. Write and parse a declarative Spanish (.lang) rule pack.
    let es_lang_src = r#"
# Spanish input bindings -> canonical English concept tokens -> Python realization
lang = "es"
bind "filtrar" -> "filter"
bind "pares" -> "even"
bind "lista" -> "list"
bind "sumar" -> "sum"
bind "arreglo" -> "array"
bind "invertir" -> "reverse"
bind "cadena" -> "string"

concept 101 = "filter even list"
concept 102 = "sum number array"
concept 103 = "reverse text string"

realize 101 [python] => "[x for x in items if x % 2 == 0]"
realize 102 [python] => "sum(items)"
realize 103 [python] => "text[::-1]"
"#;
    std::fs::write(&lang_path, es_lang_src).expect("write es.lang pack");
    let es_pack = LangRulePack::from_file(&lang_path).expect("parse es.lang pack");

    // 3. Encode Spanish prompt into a HyperVector10k query.
    let spanish_prompt = "filtrar los numeros pares de la lista";
    let query_hv = es_pack.encode_query(spanish_prompt);

    // 4. Run 3-tier SnnKernel with --trace logging enabled.
    let mut kernel = SnnKernel::new(true);
    let cold_matches = kernel.stimulate(&query_hv, &cold_mmap);
    assert_eq!(cold_matches, 1, "expected only English concept 101 to match");

    let spikes_t1 = kernel.tick(&cold_mmap);
    assert_eq!(spikes_t1, 1);
    assert!(
        kernel.hot.contains_concept(101),
        "concept 101 must be promoted to Hot ring buffer"
    );
    assert!(!kernel.hot.contains_concept(103));

    // Tick 2 triggers associative post-synaptic spike on 102 and STDP LTP on 101 -> 102.
    let spikes_t2 = kernel.tick(&cold_mmap);
    assert_eq!(spikes_t2, 1);
    let updated_weight = kernel
        .synapse_weight(101, 102)
        .expect("plastic synapse 101 -> 102 present");
    assert!(
        updated_weight > 0.75,
        "STDP LTP should strengthen 101->102 weight above 0.75, got {updated_weight}"
    );

    let trace = kernel.trace_logs().join("\n");
    for expected in ["COLD_MATCH", "PROMOTE_WARM", "SPIKE", "PROMOTE_HOT", "STDP"] {
        assert!(
            trace.contains(expected),
            "trace log missing `{expected}`:\n{trace}"
        );
    }

    // 5. Realize highest-potential Hot concept into Python via the Spanish rule pack.
    let python_out = es_pack.realize_hot(&kernel, "python");
    assert_eq!(
        python_out.as_deref(),
        Some("[x for x in items if x % 2 == 0]")
    );

    let _ = std::fs::remove_file(&hdc_path);
    let _ = std::fs::remove_file(&lang_path);
}
