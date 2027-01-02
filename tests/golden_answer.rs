//! Answering end to end on a tiny typed graph plus a one-triple seed pack: rule intents,
//! ranked facts, the confidence cut-off and the relative cut-off, per-source credit, and
//! structured personal records that survive a new session, can be forgotten (really removed,
//! and logged), and are migrated from the old sentence format, while the base image stays
//! byte-for-byte unchanged.

use std::fs;

use answer::{Answerer, Config, Sources};
use hdc_math::HyperVector10k;
use storage_mmap::{NodeMeta, RESTING_SALIENCE_Q16, ReadOnlyBase, Relation, SUPERBLOCK_FLAG_READ_ONLY_BASE, SynapseEdge, write_hdc_file_with_flags};

const NAMES: [&str; 12] = ["cat", "pet", "animal", "toy", "hot", "cold", "fire", "rain", "flooding", "dog", "garden", "vegetables"];

fn edge(to: usize, rel: Relation, weight: f32) -> SynapseEdge {
    let q = (weight * 3_276.8).round() as i16;
    let q = if rel == Relation::Antonym { -q } else { q };
    SynapseEdge { target_idx: to as u32, weight_q15: q, delay_ticks: 1, plasticity_flags: 0 }.with_relation(rel)
}

#[test]
fn answers_credits_says_it_does_not_know_and_remembers() {
    let root = std::env::temp_dir().join("peesoml_golden_answer");
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();
    // cat IsA pet (4.0), animal (2.0), toy (1.0: below the threshold); hot Antonym cold;
    // fire HasProperty hot; rain Causes flooding; dog IsA pet; garden needs rain; vegetables
    // need the garden.
    let adj: Vec<Vec<SynapseEdge>> = vec![
        vec![edge(1, Relation::IsA, 4.0), edge(2, Relation::IsA, 2.0), edge(3, Relation::IsA, 1.0)],
        vec![], vec![], vec![],
        vec![edge(5, Relation::Antonym, 1.6)],
        vec![edge(4, Relation::Antonym, 1.6)],
        vec![edge(4, Relation::HasProperty, 2.0)],
        vec![edge(8, Relation::Causes, 5.0)],
        vec![],
        vec![edge(1, Relation::IsA, 3.0)],
        vec![edge(7, Relation::HasPrerequisite, 2.0)],
        vec![edge(10, Relation::HasPrerequisite, 2.0)],
    ];
    let ids: Vec<u64> = (0..NAMES.len() as u64).map(|i| 100 + i).collect();
    let vectors: Vec<HyperVector10k> = ids.iter().map(|&i| HyperVector10k::from_seed(i)).collect();
    let (mut metas, mut edges) = (Vec::new(), Vec::new());
    for (i, a) in adj.iter().enumerate() {
        metas.push(NodeMeta {
            concept_id: ids[i],
            edge_start: edges.len() as u32,
            edge_len: a.len() as u16,
            flags: ReadOnlyBase as u16,
            base_potential: 0.1,
            base_salience_q16: RESTING_SALIENCE_Q16,
            plasticity_flags: 0,
            tag: 0,
            last_spike_tick: 0,
        });
        edges.extend_from_slice(a);
    }
    let image = root.join("cn.hdc");
    write_hdc_file_with_flags(&image, SUPERBLOCK_FLAG_READ_ONLY_BASE, &vectors, &metas, &edges).unwrap();
    let names: String = ids.iter().zip(NAMES).map(|(i, n)| format!("{i}\t{n}\n")).collect();
    fs::write(root.join("cn.hdc.names"), names).unwrap();
    fs::write(root.join("cn.hdc.source"), "dataset = TestNet\nlicense = CC0\n").unwrap();
    fs::write(root.join("cn.hdc.roles"), "definition\n").unwrap();
    let before = fs::read(&image).unwrap();
    let templates = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/answer.lang");
    let personal = root.join("personal.hdc");
    let seed = root.join("seed.toml");
    fs::write(&seed, "[bindings]\n\"froze\" = \"freeze\"\n\n[[triple]]\nid = 1\nlayer = 1\ncause = \"full_disk\"\neffect = \"system_freeze\"\ntokens = [\"disk\", \"full\", \"system\", \"freeze\"]\nresponse = \"A full disk stalls writes.\"\n").unwrap();
    let sources = Sources { conceptnet: vec![image.clone()], lod: Vec::new(), wikidata: Vec::new(), online: Vec::new(), packs: Vec::new(), dictionaries: Vec::new(), almanacs: Vec::new(), seed: Some(seed) };
    let cfg = Config { plain: 1.5, ratio: 0.5, seed_match: 0.5, recall: 0.5, ..Config::default() };

    let mut a = Answerer::open_sources(&sources, &templates, &personal, cfg).unwrap();
    let mut ask = |q: &str| a.answer(q).unwrap().text;
    assert_eq!(ask("hi"), "Hi! What would you like to know?");
    assert_eq!(ask("what is a cat?"), "A cat is a pet and an animal.", "animal is within half of pet; toy is below the cut-off");
    assert_eq!(ask("where did you learn that?"), "That came from TestNet (CC0).");
    assert_eq!(ask("what's the opposite of hot?"), "The opposite of hot is cold.");
    assert_eq!(ask("is fire hot?"), "Yes, fire can be hot.", "one source and no dev cut-off: \"can be\"");
    assert_eq!(ask("is fire cold?"), "Not that I know of: nothing I know says fire is cold.");
    assert_eq!(ask("what does rain cause?"), "Rain can cause flooding.");
    assert_eq!(ask("what do a cat and a dog have in common?"), "Cat and dog are both pet.");
    assert_eq!(
        ask("if the rain stops, what happens?"),
        "Without rain, these depend on it directly: garden. And through something else: vegetables (through garden)."
    );
    assert_eq!(ask("why flooding?"), "Flooding can be caused by rain. [read: TestNet, CC0]");
    assert_eq!(ask("where did you learn that?"), "That came from TestNet (CC0).");
    assert_eq!(ask("my disk is full and the system froze, why?"), "A full disk stalls writes. [read: the peesoML common-sense seed pack, data/common_sense_seed.toml]");
    assert!(ask("where did you learn that?").contains("seed pack"));
    assert_eq!(ask("who won the cup in 1966?"), "I don't know.");
    assert_eq!(ask("where did you learn that?"), "That didn't come from any source: I didn't know the answer.");
    assert_eq!(ask("remember that my bike is in the blue shed."), "OK, I'll remember that your bike is in the blue shed.");
    drop(a);

    // A new session reads the records back.
    let mut b = Answerer::open(&image, &templates, &personal, cfg).unwrap();
    assert_eq!(b.answer("where is my bike?").unwrap().text, "You told me that your bike is in the blue shed.");
    let today = answer::personal::today();
    assert_eq!(
        b.answer("where did you learn that?").unwrap().text,
        format!("You told me that yourself: it's in your personal memory, told by user, on {today} (record 1).")
    );
    assert_eq!(b.answer("when is my bike?").unwrap().text, "I don't know.", "the slot asked for must fit");
    assert_eq!(b.answer("what is my favourite song?").unwrap().text, "You haven't told me that. If you do, I'll remember it.");
    let r = &b.personal.records[0];
    assert_eq!((r.subject.as_str(), r.relation.as_str(), r.value.as_str()), ("bike", "is", "in the blue shed"));
    assert_eq!(b.answer("forget that my bike is in the blue shed").unwrap().text, "OK, I've forgotten that your bike is in the blue shed.");
    assert_eq!(b.answer("forget my holiday plans").unwrap().text, "I don't have anything like that to forget.");
    assert_eq!(b.answer("where is my bike?").unwrap().text, "I don't know.");
    drop(b);
    let records = fs::read_to_string(root.join("personal.hdc.records")).unwrap();
    assert!(!records.contains("bike"), "a forgotten record is really gone");
    let audit = fs::read_to_string(root.join("personal.hdc.audit.log")).unwrap();
    assert_eq!(audit, format!("{today}\tremember\trecord 1\n{today}\tforget\trecord 1\n"), "logged, without the content");
    let c = answer::Answerer::open(&image, &templates, &personal, cfg).unwrap();
    assert_eq!(c.personal.count(), 0, "still gone in a new session");
    drop(c);

    // Sentences in the old format are moved into records once, and the old file goes.
    let old = root.join("old.hdc");
    fs::write(format!("{}.lang", old.display()), "lang = \"en\"\nrealize 42 [text] => \"[Remembered] my server backup runs on Sunday nights\"\n").unwrap();
    let mut m = Answerer::open(&image, &templates, &old, cfg).unwrap();
    assert!(!root.join("old.hdc.lang").exists());
    let r = m.personal.records[0].clone();
    assert_eq!((r.subject.as_str(), r.slot.to_string().as_str(), r.date.as_str()), ("server backup", "when", "unknown"));
    assert!(r.source.contains("migrated"));
    assert_eq!(m.answer("when does my server backup run?").unwrap().text, "You told me that your server backup runs on Sunday nights.");
    m.personal.edit(1, "value", "on Saturday nights").unwrap();
    assert_eq!(m.answer("when does my server backup run?").unwrap().text, "You told me that your server backup runs on Saturday nights.");
    assert!(m.personal.records[0].source.ends_with(&format!("; edited by user {today}")));
    assert_eq!(m.personal.search("saturday backup").len(), 1);
    m.personal.delete(1, "delete").unwrap();
    assert_eq!(m.answer("when does my server backup run?").unwrap().text, "I don't know.");
    assert_eq!(fs::read(&image).unwrap(), before, "the base image is never written");
    assert!(storage_mmap::HdcMmap::open(&personal).is_ok());

    // What a question left unanswered asks to look up: the whole name, as typed; never a verb
    // or a leftover word; "it" with nothing before it asks which one.
    use answer::research::Target;
    let mut t = Answerer::open(&image, &templates, &root.join("target.hdc"), cfg).unwrap();
    let mut look = |q: &str| {
        let r = t.answer(q).unwrap();
        match t.target(q, &r) {
            Target::Name { typed, question, .. } => format!("{typed} | {}", understand::text::normalise(&question)),
            other => format!("{other:?}"),
        }
    };
    assert_eq!(look("who is Tate McRae?"), "Tate McRae | who is tate mcrae");
    assert_eq!(look("who is the lead singer of the zorb goats?"), "the zorb goats | who is the lead singer of the zorb goats");
    assert_eq!(look("when was it founded?"), "Unclear(\"it\")");
    assert_eq!(look("what is my tax rate?"), "Nothing");
    assert_eq!(look("is it true that Ada Blick wrote it?"), "Ada Blick | is it true that ada blick wrote it");
}
