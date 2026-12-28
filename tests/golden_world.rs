//! The wide Wikidata import run the way the container runs it, with the real program: from a
//! folder without `data/`, and from a cache that is already complete.

#[path = "support/world.rs"]
mod world;

use std::fs;
use std::path::Path;
use std::process::Command;

use wikidata::fetch::Cache;
use wikidata::wide;

/// Runs the program in `home`: whether it worked, and what it said.
fn peeso(home: &Path, args: &[&str]) -> (bool, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_peeso-cli")).args(args).current_dir(home).output().unwrap();
    (out.status.success(), String::from_utf8_lossy(&[out.stdout, out.stderr].concat()).into_owned())
}

#[test]
fn builds_from_a_ready_cache_in_any_folder_and_names_a_missing_file() {
    let root = std::env::temp_dir().join(format!("peesoml_golden_world_{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();
    wide::fetch(&Cache::new(&root.join("cache")), &mut world::Tiny).unwrap();
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
    let never = data.join("wikidata/never-say.tsv");
    let compile = ["compile-wikidata", "--wide", "--cache", "cache", "--never-say", never.to_str().unwrap(), "--out", "world.almanac"];
    let fetch = ["wikidata-fetch", "--wide", "--cache", "cache"];

    let (ok, said) = peeso(&root, &fetch);
    assert!(ok && said.contains(" 0 queries sent"), "{said}");
    let (ok, said) = peeso(&root, &compile);
    assert!(ok && !said.contains("missing"), "{said}");
    let almanac = fs::read_to_string(root.join("world.almanac")).unwrap();
    assert!(almanac.contains("Zorbia") && almanac.contains("Daxton"), "{almanac}");

    // The narrow import does need its list of roots, and says which file isn't there.
    let (ok, said) = peeso(&root, &["compile-wikidata", "--cache", "cache"]);
    assert!(!ok && said.contains("data/wikidata/roots.tsv"), "{said}");

    // An answer that is there but can't be read is an error, never a reason to ask again.
    let answer = format!("cache/{}", wide::path(wide::slices()[0], "labels"));
    fs::remove_file(root.join(&answer)).unwrap();
    fs::create_dir(root.join(&answer)).unwrap();
    for args in [&fetch[..], &compile[..]] {
        let (ok, said) = peeso(&root, args);
        assert!(!ok && said.contains(&answer), "{said}");
    }
    fs::remove_dir_all(&root).unwrap();
}
