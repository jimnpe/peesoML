//! Reading a page with no network: a saved page (written for this test) goes through
//! trafilatura-rust, the pattern rules and the matcher into the quarantine overlay. Facts keep
//! their page, site, date and licence and never the page's text; one site's fact stays "not
//! yet confirmed", a second independent site confirms it, the user can approve, edit and delete
//! facts, and answers use online facts only with their credit in the reply.

use std::fs;

use answer::{Answerer, Config, Sources};
use hdc_math::HyperVector10k;
use online::extract::Trafilatura;
use online::fetch::Page;
use online::read::{Mode, read_page};
use online::words::WordClasses;
use online::store::Store;
use storage_mmap::{NodeMeta, RESTING_SALIENCE_Q16, ReadOnlyBase, SUPERBLOCK_FLAG_READ_ONLY_BASE, write_hdc_file_with_flags};
use wonder::encode::memory::ConceptMemory;

const NAMES: [&str; 10] = ["overheating", "data loss", "fan", "btrfs", "file system", "swap file", "memory", "bootloader", "booting", "interference"];

fn page(site: &str, para: &str) -> Page {
    let html = format!(
        "<!DOCTYPE html><html lang=\"en\"><head><title>Storage notes</title><meta name=\"author\" content=\"A. Writer\"></head><body><nav><a href=\"/\">Home</a></nav><main><article><h1>Storage notes</h1>\
<p>{para}</p>\
<p>Readers often ask about disks, so this page collects a few plain notes about them that were checked against the manuals and tried on several machines over the years.</p>\
</article></main><footer>Footer text zebra-quartz</footer></body></html>"
    );
    Page { url: format!("https://{site}/storage"), html: html.into_bytes() }
}

#[test]
fn reads_offline_quarantines_confirms_and_credits() {
    let root = std::env::temp_dir().join("peesoml_golden_online");
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();
    let image = root.join("concepts.hdc");
    let vectors: Vec<HyperVector10k> = NAMES.iter().map(|n| HyperVector10k::from_label(n)).collect();
    let metas: Vec<NodeMeta> = (0..NAMES.len())
        .map(|i| NodeMeta { concept_id: i as u64 + 1, edge_start: 0, edge_len: 0, flags: ReadOnlyBase as u16, base_potential: 0.1, base_salience_q16: RESTING_SALIENCE_Q16, plasticity_flags: 0, tag: 0, last_spike_tick: 0 })
        .collect();
    write_hdc_file_with_flags(&image, SUPERBLOCK_FLAG_READ_ONLY_BASE, &vectors, &metas, &[]).unwrap();
    fs::write(format!("{}.names", image.display()), NAMES.iter().enumerate().map(|(i, n)| format!("{}\t{n}\n", i + 1)).collect::<String>()).unwrap();
    let mut mem = ConceptMemory::open(&[image.as_path()], 0.85).unwrap();

    let para = "Overheating causes data loss on old disks. Btrfs is a modern file system for Linux. A swap file is used for memory when RAM runs out. Booting requires a bootloader. Interference does not cause data loss.";
    let r = read_page(&page("notes.example.org", para), &Trafilatura::new(), &mut mem, &WordClasses::default(), "2026-12-19", Mode::General);
    assert!(r.extracted && r.title == "Storage notes", "{r:?}");
    let facts: Vec<String> = r.facts.iter().map(|(f, ..)| format!("{} {} {}", f.from, f.relation.name(), f.to)).collect();
    assert_eq!(facts, ["overheating Causes data loss", "btrfs IsA file system", "swap file UsedFor memory", "booting HasPrerequisite bootloader"]);

    let overlay = root.join("online.hdc");
    let mut store = Store::open(&overlay).unwrap();
    for (f, ..) in &r.facts {
        store.add(f.clone());
    }
    assert!(store.add(r.facts[0].0.clone()).is_none(), "the same page gives a fact once");
    assert!(!store.trusted(&store.records[0]));
    // A second, independent site says the same: confirmed.
    let other = read_page(&page("another.example.net", "Btrfs is a file system with snapshots and checksums for every block."), &Trafilatura::new(), &mut mem, &WordClasses::default(), "2026-12-19", Mode::General);
    for (f, ..) in &other.facts {
        store.add(f.clone());
    }
    let btrfs = store.records.iter().find(|r| r.from == "btrfs").unwrap().clone();
    assert_eq!(store.status(&btrfs), "confirmed by 2 sites");
    store.approve(store.records[0].id);
    assert_eq!(store.status(&store.records[0]), "approved by you");
    store.edit(store.records[2].id, "to", "memory").unwrap();
    let gone = store.delete(store.records[3].id).unwrap();
    assert_eq!(gone.from, "booting");
    store.save().unwrap();
    let saved = fs::read_to_string(Store::records_path(&overlay)).unwrap();
    assert!(!saved.contains("modern") && !saved.contains("snapshots") && !saved.contains("zebra"), "no page text is stored");
    assert!(saved.contains("https://notes.example.org/storage") && saved.contains("Storage notes"));

    let templates = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/answer.lang");
    let sources = Sources { conceptnet: vec![image.clone()], online: vec![overlay.clone()], ..Sources::default() };
    let mut a = Answerer::open_sources(&sources, &templates, &root.join("personal.hdc"), Config::default()).unwrap();
    let reply = a.answer("what is btrfs?").unwrap();
    assert!(reply.text.starts_with("Btrfs is a file system.") && reply.text.ends_with("(notes.example.org, read online: https://notes.example.org/storage)"), "{}", reply.text);
    // The details are for whoever asks for them.
    let details = a.answer("where did you learn that?").unwrap();
    assert!(details.text.contains("\"Storage notes\" on ") && details.text.contains("confirmed by 2 sites"), "{}", details.text);
    let reply = a.answer("what is a swap file used for?").unwrap();
    assert!(reply.text.contains(", read online: https://"), "{}", reply.text);
    assert!(a.answer("where did you learn that?").unwrap().text.contains("not yet confirmed"));
    // With no overlay at all, answers are as before.
    let mut plain = Answerer::open_sources(&Sources { conceptnet: vec![image], ..Sources::default() }, &templates, &root.join("p2.hdc"), Config::default()).unwrap();
    assert_eq!(plain.answer("what is btrfs?").unwrap().text, "I don't know what btrfs is. If you tell me, I'll remember it.");
}
