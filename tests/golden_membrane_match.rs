//! The matcher from end to end on a small made-up world: two things share every name, and only
//! what surrounds them tells which one is meant.

use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};

use flate2::{Compression, write::GzEncoder};
use peeso_membrane::clues::{self, Vocab};
use peeso_membrane::match_cmd::{Opts, choose, finish};
use peeso_membrane::own_cmd::{Paths, load};
use peeso_membrane::{near, own, pack_cmd};

const WORDS: usize = 600;

fn scratch() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("membrane-match-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn gz(path: PathBuf, text: &str) -> PathBuf {
    let mut w = GzEncoder::new(File::create(&path).unwrap(), Compression::fast());
    w.write_all(text.as_bytes()).unwrap();
    w.finish().unwrap();
    path
}

fn put(path: PathBuf, text: &str) -> PathBuf {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, text).unwrap();
    path
}

/// Every word is a tool and an animal. ConceptNet knows it as an animal for even numbers, as a
/// tool for odd ones; every tenth one links to an item peesoML doesn't have.
fn world(dir: &Path) -> (Paths, Opts) {
    let (mut dump, mut words, mut almanac) = (String::new(), String::new(), String::from("#credit\tx\n"));
    let fact = |relation: &str, a: &str, b: &str, from: &str| format!("/a/x\t/r/{relation}\t{a}\t{b}\t{{\"dataset\": \"{from}\"}}\n");
    for i in 0..WORDS {
        let (name, uri) = (format!("thing{i}x"), format!("/c/en/thing{i}x"));
        words += &format!("{i}\t{name}\t{name}\n");
        let kind = if i % 2 == 0 { "animal" } else { "tool" };
        dump += &fact("IsA", &uri, &format!("/c/en/{kind}"), "/d/conceptnet/4/en");
        // The tool is the better known of the two, so fame alone is wrong half of the time.
        almanac += &format!("{name}\t=\tQ{i}1\t50\t{name}\tanimal\tcreated\n{name}\t=\tQ{i}2\t90\t{name}\ttool\tcreated\n");
        let item = if i % 10 == 0 { format!("Q{i}9") } else { format!("Q{i}{}", 1 + i % 2) };
        dump += &fact("ExternalURL", &uri, &format!("http://wikidata.dbpedia.org/resource/{item}"), "/d/dbpedia/en");
    }
    dump += &fact("IsA", "/c/en/thing0x/n/wn/animal", "/c/en/wordnetsecret", "/d/wordnet/3.1");
    dump += &fact("ExternalURL", "/c/en/thing0x/n/wn/animal", "http://wordnet-rdf.princeton.edu/wn31/100000001-n", "/d/wordnet/3.1");
    let dump = gz(dir.join("dump.csv.gz"), &dump);
    let (links, near_file) = (dir.join("links.tsv"), dir.join("near.tsv"));
    own::conceptnet_links(&dump, &links).unwrap();
    near::collect(&dump, &links, &near_file).unwrap();
    put(dir.join("cache/labels-v2/00000.tsv"), "?item\t?kind\t?name\t?lang\n");
    put(dir.join("cache/keys/P8814.tsv"), "?item\t?st\t?id\n<http://www.wikidata.org/entity/Q01>\t<http://www.wikidata.org/entity/statement/Q01-S>\t\"00000001-n\"\n");
    put(dir.join("cache/keys/P5063.tsv"), "?item\t?st\t?id\n");
    // Item Q109 is missing, but Wikidata has merged it into Q101 since.
    put(dir.join("cache/keys/merged-v1/00000.tsv"), "?old\t?new\n<http://www.wikidata.org/entity/Q109>\t<http://www.wikidata.org/entity/Q101>\n");
    // Made up. Nothing reads it.
    put(dir.join("personal.hdc.records"), "my sister Zelmira keeps thing3x in the attic\n");
    let paths = Paths {
        conceptnet_links: links,
        conceptnet_names: put(dir.join("conceptnet.hdc.names"), &words),
        dictionary_xml: gz(dir.join("wn.xml.gz"), "<Lemma writtenForm=\"thing0x\" partOfSpeech=\"n\"/>\n<Sense id=\"a\" synset=\"oewn-00000001-n\"/>\n<Synset id=\"oewn-00000001-n\" ili=\"i1\" lexfile=\"noun.animal\">\n<Definition>a small rodent</Definition>\n"),
        dictionary: put(dir.join("english.dict"), "#credit\tx\nthing0x\tnoun\t9\ta small rodent\n"),
        wikidata_cache: dir.join("cache"),
        almanac: put(dir.join("world.almanac"), &almanac),
        pack: put(dir.join("facts.txt"), "# c\nthing3x | IsA | tool\nthing0x | UsedFor | nothing\n"),
        drives: put(dir.join("observed.tsv"), "# c\n"),
        out: dir.join("pairs"),
    };
    let opts = Opts { near: near_file, out: dir.join("matcher"), seed: 5, old_seed: 7, dump: None };
    (paths, opts)
}

#[test]
fn learns_which_namesake_is_meant_and_scores_the_unseen_half_once() {
    let dir = scratch();
    let (paths, opts) = world(&dir);

    let s = load(&paths).unwrap();
    assert!(s.cn_wd.contains_key(&("/c/en/thing10x".into(), "Q101".into())), "a merged item is followed");
    assert!(s.cn_wd.contains_key(&("/c/en/thing20x".into(), "Q209".into())));

    let facts = near::read(&opts.near).unwrap();
    for wordnet in [false, true] {
        let mut v = Vocab::default();
        let c = clues::conceptnet(&s.cn, &facts, wordnet, &mut v);
        let secret = v.bag(["wordnetsecret"])[0];
        let clue = &c["/c/en/thing0x/n/wn/animal"];
        assert_eq!(clue.kind.contains(&secret), wordnet, "WordNet's facts only when asked for");
        assert_eq!(clue.category.is_some() || clue.speech.is_some(), wordnet, "nor what its IDs say");
    }

    choose(&paths, &opts).unwrap();
    assert!(!dir.join("matcher/held-out.scored").exists());
    let first = fs::read_to_string(dir.join("matcher/conceptnet-to-wikidata.without-wordnet.matcher")).unwrap();
    choose(&paths, &opts).unwrap();
    assert_eq!(first, fs::read_to_string(dir.join("matcher/conceptnet-to-wikidata.without-wordnet.matcher")).unwrap(), "the same training gives the same matcher");

    assert_eq!(pack_cmd::sheet(&paths, &opts).unwrap(), 4 + 1, "two names in ConceptNet and Wikidata, one in the dictionary");
    let sheet = fs::read_to_string(dir.join("matcher/pack-sheet.tsv")).unwrap();
    assert!(sheet.contains("thing3x\tWikidata\tis a kind of tool\tQ31\tthing3x (animal, Q31)"), "{sheet}");
    assert!(!sheet.contains("confidence"), "the sheet doesn't show the matcher's answer");

    finish(&paths, &opts).unwrap();
    let done = fs::read_to_string(dir.join("matcher/conceptnet-to-wikidata.without-wordnet.held-out.tsv")).unwrap();
    let count = |outcome: &str| done.lines().filter(|l| l.starts_with(outcome) && l.contains("shared name")).count();
    assert!(count("Right") > 100 && count("Wrong") == 0, "{} right, {} wrong", count("Right"), count("Wrong"));
    assert!(finish(&paths, &opts).unwrap_err().to_string().contains("scored already"));

    for folder in ["matcher", "pairs"] {
        for f in fs::read_dir(dir.join(folder)).into_iter().flatten() {
            assert!(!fs::read_to_string(f.unwrap().path()).unwrap().contains("Zelmira"));
        }
    }
    fs::remove_dir_all(dir).unwrap();
}
