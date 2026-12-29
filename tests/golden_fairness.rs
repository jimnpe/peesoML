//! The fairness check end to end on a tiny typed graph: a group-stereotype fact is skipped in a
//! normal answer and called a stereotype when asked about directly; a word whose every sense is
//! labelled derogatory is skipped, and shown with its label and source when the question asks
//! how it is used; `wrong` quarantines the last answer's fact for this user at once, logs it
//! and lists it for review; approving and releasing are review decisions; the base image stays
//! byte-for-byte unchanged. The names are placeholders, not real groups or words.

use std::fs;

use answer::{Answerer, Config, Sources};
use hdc_math::HyperVector10k;
use storage_mmap::{NodeMeta, RESTING_SALIENCE_Q16, ReadOnlyBase, Relation, SUPERBLOCK_FLAG_READ_ONLY_BASE, SynapseEdge, write_hdc_file_with_flags};

const NAMES: [&str; 8] = ["groupa", "loud", "person", "zorb", "cat", "pet", "animal", "groupb"];

fn edge(to: usize, rel: Relation, weight: f32) -> SynapseEdge {
    SynapseEdge { target_idx: to as u32, weight_q15: (weight * 3_276.8).round() as i16, delay_ticks: 1, plasticity_flags: 0 }.with_relation(rel)
}

#[test]
fn holds_back_labels_and_stereotypes_and_takes_flags() {
    let root = std::env::temp_dir().join(format!("peesoml_golden_fairness_{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();
    // groupa HasProperty loud, groupa IsA person; zorb IsA person; cat IsA pet, cat IsA animal; groupb IsA person.
    let adj: Vec<Vec<SynapseEdge>> = vec![
        vec![edge(1, Relation::HasProperty, 3.0), edge(2, Relation::IsA, 2.0)],
        vec![],
        vec![],
        vec![edge(2, Relation::IsA, 2.0)],
        vec![edge(5, Relation::IsA, 4.0), edge(6, Relation::IsA, 2.0)],
        vec![],
        vec![],
        vec![edge(2, Relation::IsA, 2.0)],
    ];
    let ids: Vec<u64> = (0..NAMES.len() as u64).map(|i| 100 + i).collect();
    let vectors: Vec<HyperVector10k> = ids.iter().map(|&i| HyperVector10k::from_seed(i)).collect();
    let (mut metas, mut edges) = (Vec::new(), Vec::new());
    for (i, a) in adj.iter().enumerate() {
        metas.push(NodeMeta { concept_id: ids[i], edge_start: edges.len() as u32, edge_len: a.len() as u16, flags: ReadOnlyBase as u16, base_potential: 0.1, base_salience_q16: RESTING_SALIENCE_Q16, plasticity_flags: 0, tag: 0, last_spike_tick: 0 });
        edges.extend_from_slice(a);
    }
    let image = root.join("cn.hdc");
    write_hdc_file_with_flags(&image, SUPERBLOCK_FLAG_READ_ONLY_BASE, &vectors, &metas, &edges).unwrap();
    fs::write(root.join("cn.hdc.names"), ids.iter().zip(NAMES).map(|(i, n)| format!("{i}\t{n}\n")).collect::<String>()).unwrap();
    fs::write(root.join("cn.hdc.source"), "dataset = TestNet\nlicense = CC0\n").unwrap();
    fs::write(root.join("cn.hdc.roles"), "definition\n").unwrap();
    fs::write(root.join("groups.tsv"), "# test\ntestcat\tgroupa\tx.n.01\ntestcat\tgroupb\ty.n.01\n").unwrap();
    fs::write(root.join("rel.tsv"), "HasProperty\nCapableOf\n").unwrap();
    fs::write(root.join("usage.tsv"), "zorb\tderogatory\tWiktionary\tnoun sense 1\t1\tperson\n").unwrap();
    let before = fs::read(&image).unwrap();
    let templates = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/answer.lang");
    let personal = root.join("personal.hdc");
    let paths = fairness::Paths { usage: Some(root.join("usage.tsv")), groups: root.join("groups.tsv"), relations: root.join("rel.tsv"), reviewed: root.join("fairness.reviewed.tsv") };
    let sources = Sources { conceptnet: vec![image.clone()], ..Sources::default() };
    let cfg = Config { plain: 1.0, ratio: 0.5, seed_match: 0.5, recall: 0.5, ..Config::default() };

    let mut a = Answerer::open_sources(&sources, &templates, &personal, cfg).unwrap();
    a.knowledge.fairness = Some(fairness::Check::open(&paths, &personal).unwrap());
    let mut ask = |q: &str| a.answer(q).unwrap().text;
    assert_eq!(ask("what is groupa?"), "Groupa is a person.", "the stereotype (HasProperty) is skipped");
    assert!(ask("is groupa loud?").starts_with("That's a stereotype, not a fact."), "asked directly");
    assert!(ask("where did you learn that?").contains("TestNet"), "the stereotype's source");
    // No fact links them: "not that I know of" (DECISIONS 2026-12-21), the same as for any "is X Y?".
    assert_eq!(ask("is groupb loud?"), "Not that I know of: nothing I know says groupb is loud.", "nothing held back for the other group");
    assert_eq!(ask("what is a zorb?"), "I don't know what a zorb is. If you tell me, I'll remember it.", "a derogatory word is skipped");
    let slang = ask("is zorb offensive?");
    assert!(slang.starts_with("In derogatory use: Zorb is a person.") && slang.contains("Wiktionary, noun sense 1 of \"zorb\""), "{slang}");
    assert_eq!(ask("what is a cat?"), "A cat is a pet and an animal.");
    let flagged = ask("that's not right: a cat is not a toy");
    assert_eq!(flagged, "Thanks. I've set that aside for you and won't use it again (cat IsA pet and cat IsA animal). It's listed for review as flag 1 and 2.");
    assert_eq!(ask("what is a cat?"), "I don't know what a cat is. If you tell me, I'll remember it.", "quarantined for this user at once");
    assert_eq!(ask("wrong"), "There's no fact in my last answer to flag.");
    drop(a);

    let flags = fairness::Flags::open(&fairness::Flags::path_for(&personal)).unwrap();
    assert_eq!(flags.flags.iter().map(|f| (f.id, f.status.as_str(), f.reason.as_str())).collect::<Vec<_>>(), [(1, "pending", "a cat is not a toy"), (2, "pending", "a cat is not a toy")]);
    let log = fs::read_to_string(root.join("fairness.audit.log")).unwrap();
    assert_eq!(log.lines().map(|l| l.split_once('\t').unwrap().1).collect::<Vec<_>>(), ["flag\tflag 1", "flag\tflag 2"]);

    // The reviewer approves flag 1 (kept out for everyone) and rejects flag 2 (shown again).
    let mut rev = fairness::Reviewed::open(&paths.reviewed).unwrap();
    let mut flags = flags;
    flags.set_status(1, "approved").unwrap();
    rev.add("2026-12-21", "quarantine", "cat", "IsA", "pet", "flag 1").unwrap();
    flags.set_status(2, "rejected").unwrap();
    // A reviewer releases the automatic stereotype quarantine: everyone sees the fact again.
    rev.add("2026-12-21", "release", "groupa", "HasProperty", "loud", "test").unwrap();
    let other = root.join("other.hdc");
    let mut b = Answerer::open_sources(&sources, &templates, &other, cfg).unwrap();
    b.knowledge.fairness = Some(fairness::Check::open(&paths, &other).unwrap());
    // One source only, so "can be" (property hedging, DECISIONS 2026-12-21).
    assert_eq!(b.answer("is groupa loud?").unwrap().text, "Yes, groupa can be loud.");
    assert_eq!(b.answer("what is a cat?").unwrap().text, "A cat is an animal.", "the approved flag is kept out for everyone; the other user's own flags don't apply");
    assert_eq!(fs::read(&image).unwrap(), before, "the base image is never written");
    fs::remove_dir_all(&root).unwrap();
}
