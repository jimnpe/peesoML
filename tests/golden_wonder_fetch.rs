use std::collections::HashSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use wonder::fetch::manifest::{BookStatus, Manifest};
use wonder::fetch::paragraphs::split_paragraphs;
use wonder::fetch::rights::save_ids;
use wonder::fetch::source::{BookSource, LocalMirror, decode_text, mirror_dir};
use wonder::fetch::spool::read_book;
use wonder::fetch::strip::strip_boilerplate;
use wonder::{DataPaths, FetchConfig, fetch_books, load_eligible};

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/gutenberg").join(name)
}

fn body_of(name: &str, latin1: bool) -> String {
    strip_boilerplate(&decode_text(&fs::read(fixture(name)).unwrap(), latin1)).expect("start marker")
}

fn assert_no_boilerplate(body: &str) {
    let lower = body.to_lowercase();
    for needle in ["gutenberg", "license", "small print", "produced by", "prepared by", "lawyers", "release date", "full license"] {
        assert!(!lower.contains(needle), "boilerplate {needle:?} left in body:\n{body}");
    }
}

#[test]
fn strips_modern_utf8_book_and_keeps_chapters() {
    let body = body_of("modern_utf8.txt", false);
    assert_no_boilerplate(&body);
    let paras = split_paragraphs(&body, 8);
    assert_eq!(paras.len(), 4, "{paras:#?}");
    assert!(paras[0].text.starts_with("Every morning the keeper walked down to the rocks"));
    assert_eq!(paras[0].chapter, Some(1));
    assert_eq!(paras[2].chapter, Some(2));
    assert!(paras[3].text.starts_with("He wrote the numbers carefully"));
}

#[test]
fn strips_older_crlf_book_with_both_end_markers() {
    let body = body_of("older_crlf.txt", false);
    assert!(!body.contains('\r'));
    assert_no_boilerplate(&body);
    let paras = split_paragraphs(&body, 8);
    assert_eq!(paras.len(), 3, "{paras:#?}");
    assert_eq!(paras[0].chapter, Some(1));
    assert!(paras[2].text.ends_with("once winter comes."));
    assert_eq!(paras[2].chapter, Some(2));
}

#[test]
fn strips_small_print_latin1_book() {
    let body = body_of("small_print_latin1.txt", true);
    assert_no_boilerplate(&body);
    let paras = split_paragraphs(&body, 8);
    assert_eq!(paras.len(), 3, "{paras:#?}");
    assert!(paras[0].text.contains("café by the bridge"));
    assert!(paras.iter().all(|p| p.chapter.is_none()));
}

/// Wraps a source, counting calls and failing the first request for one id.
struct CountingSource {
    inner: LocalMirror,
    calls: Vec<u32>,
    fail_once: Option<u32>,
}

impl BookSource for CountingSource {
    fn fetch_text(&mut self, id: u32, max_bytes: u64) -> io::Result<Option<String>> {
        self.calls.push(id);
        if self.fail_once == Some(id) {
            self.fail_once = None;
            return Err(io::Error::other("simulated network drop"));
        }
        self.inner.fetch_text(id, max_bytes)
    }
}

fn put(mirror: &Path, id: u32, suffix: &str, src: &str) {
    let dir = mirror.join(mirror_dir(id));
    fs::create_dir_all(&dir).unwrap();
    fs::copy(fixture(src), dir.join(format!("{id}{suffix}.txt"))).unwrap();
}

#[test]
fn manifest_resumes_without_refetching() {
    let root = std::env::temp_dir().join("peesoml_golden_wonder_fetch");
    let _ = fs::remove_dir_all(&root);
    let paths = DataPaths::new(&root.join("data"));
    let mirror = root.join("mirror");

    // Catalog: 5 English texts plus rows that must be filtered out.
    fs::create_dir_all(paths.catalog_csv.parent().unwrap()).unwrap();
    fs::write(
        &paths.catalog_csv,
        "Text#,Type,Issued,Title,Language,Authors,Subjects,LoCC,Bookshelves\n\
         90001,Text,2024-03-03,The Tide Pool Keeper,en,\"Example, A. N.\",,,\n\
         90002,Text,2008-06-05,Notes on Clockwork,en,\"Sample, B.\",,,\n\
         90003,Text,1993-01-01,Winter Letters,en,\"Placeholder, C.\",,,\n\
         90004,Text,2001-01-01,Lost Book,en,Nobody,,,\n\
         90005,Text,2001-01-01,No Markers,en,Nobody,,,\n\
         90006,Text,2001-01-01,Copyrighted,en,Nobody,,,\n\
         90007,Text,2001-01-01,French,fr,Nobody,,,\n",
    )
    .unwrap();
    let pd: HashSet<u32> = [90001, 90002, 90003, 90004, 90005, 90007].into_iter().collect();
    save_ids(&paths.public_domain_ids, &pd).unwrap();

    put(&mirror, 90001, "-0", "modern_utf8.txt");
    put(&mirror, 90002, "", "older_crlf.txt");
    put(&mirror, 90003, "-8", "small_print_latin1.txt");
    fs::create_dir_all(mirror.join(mirror_dir(90005))).unwrap();
    fs::write(mirror.join(mirror_dir(90005)).join("90005.txt"), "No markers here at all.\n").unwrap();
    // 90004 has no file on the mirror.

    let entries = load_eligible(&paths).unwrap();
    assert_eq!(entries.iter().map(|e| e.id).collect::<Vec<_>>(), vec![90001, 90002, 90003, 90004, 90005]);

    let mut source = CountingSource { inner: LocalMirror { root: mirror.clone() }, calls: vec![], fail_once: Some(90002) };
    let cfg = FetchConfig { limit: 2, ..FetchConfig::default() };

    // Run 1: only two books, and the network "drops" if 90002 comes up.
    let mut manifest = Manifest::open(&paths.manifest).unwrap();
    let s1 = fetch_books(&entries, &paths, &mut manifest, &mut source, &cfg, || false).unwrap();
    assert_eq!(s1.fetched + s1.missing + s1.rejected + s1.failed, 2);
    let first_calls = source.calls.clone();

    // Simulate a crash mid-append: a torn final line must be ignored, not corrupt the manifest.
    fs::write(&paths.manifest, fs::read_to_string(&paths.manifest).unwrap() + "90003\tfetc").unwrap();

    // Run 2 and 3 resume from disk with a big limit until nothing is left.
    for _ in 0..2 {
        let mut manifest = Manifest::open(&paths.manifest).unwrap();
        let cfg = FetchConfig { limit: 100, ..cfg.clone() };
        fetch_books(&entries, &paths, &mut manifest, &mut source, &cfg, || false).unwrap();
    }
    let manifest = Manifest::open(&paths.manifest).unwrap();
    assert_eq!(manifest.get(90001).unwrap().status, BookStatus::Fetched);
    assert_eq!(manifest.get(90002).unwrap().status, BookStatus::Fetched, "failed book retried");
    assert_eq!(manifest.get(90003).unwrap().status, BookStatus::Fetched);
    assert_eq!(manifest.get(90004).unwrap().status, BookStatus::Missing);
    assert_eq!(manifest.get(90005).unwrap().status, BookStatus::Rejected);
    assert_eq!(manifest.get(90001).unwrap().chapters, 2);
    assert_eq!(manifest.get(90001).unwrap().title, "The Tide Pool Keeper");
    assert_eq!(manifest.get(90003).unwrap().paragraphs, 3);

    // Books finished in run 1 were never requested again.
    for id in &first_calls {
        if *id != 90002 {
            assert_eq!(source.calls.iter().filter(|c| *c == id).count(), 1, "book {id} refetched");
        }
    }
    // Every book requested once, except the one that failed and was retried.
    assert_eq!(source.calls.len(), 6);

    // A further run does nothing.
    let mut manifest = Manifest::open(&paths.manifest).unwrap();
    let s4 = fetch_books(&entries, &paths, &mut manifest, &mut source, &cfg, || false).unwrap();
    assert_eq!((s4.already_done, s4.fetched + s4.failed), (5, 0));

    // The spool holds clean paragraphs; the manifest holds metadata only.
    let spooled = read_book(&paths.spool_dir, 90001).unwrap();
    assert_eq!(spooled.len(), 4);
    let manifest_text = fs::read_to_string(&paths.manifest).unwrap();
    for p in &spooled {
        assert!(!manifest_text.contains(&p.text[..30]), "manifest contains book text");
    }
}
