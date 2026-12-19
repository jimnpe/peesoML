//! Wikidata import end to end with a fake query service: roots are checked by label, every
//! answer is cached and never asked again (so the build runs offline), properties map to typed
//! edges (has cause the other way round), aliases become synonyms, excluded classes are left
//! out, English labels win over `mul` ones and `mul` labels fill in, and answers find the facts with their item and statement IDs as credit.

use std::fs;
use std::io;

use answer::{Answerer, Config, Sources};
use wikidata::compile::compile;
use wikidata::fetch::{Cache, Endpoint, fetch};
use wikidata::parse_roots;

const E: &str = "<http://www.wikidata.org/entity/";
const S: &str = "<http://www.wikidata.org/entity/statement/";

struct Fake {
    sent: usize,
}

fn row(cells: &[&str]) -> String {
    cells.join("\t") + "\n"
}

impl Endpoint for Fake {
    fn query(&mut self, q: &str) -> io::Result<String> {
        self.sent += 1;
        let ent = |q: &str| format!("{E}{q}>");
        if q.contains("?label WHERE") {
            let label = if q.contains("wd:Q174989") { "file system" } else { "video game" };
            return Ok(format!("?label\n\"{label}\"@en\n"));
        }
        if q.contains("SELECT DISTINCT ?item") {
            let items: &[&str] = if q.contains("wd:Q174989") { &["Q174989", "Q1", "Q2", "Q3"] } else { &["Q7889"] };
            return Ok(std::iter::once("?item\n".to_string()).chain(items.iter().map(|i| format!("{}\n", ent(i)))).collect());
        }
        if q.contains("schema:about") {
            return Ok(format!("?item\t?title\n{}\t\"Ext4\"@en\n", ent("Q1")));
        }
        if q.contains("p:P31") {
            let st = |id: &str| format!("{S}{id}>");
            let mut t = "?item\t?prop\t?st\t?value\t?vlabel\t?vlang\n".to_string();
            t += &row(&[&ent("Q1"), "\"P31\"", &st("Q1-AAA"), &ent("Q174989"), "\"file system\"@en", "\"en\""]);
            t += &row(&[&ent("Q1"), "\"P279\"", &st("Q1-BBB"), &ent("Q174989"), "\"file system\"@en", "\"en\""]);
            t += &row(&[&ent("Q1"), "\"P366\"", &st("Q1-CCC"), &ent("Q9"), "\"storing files\"@en", "\"en\""]);
            t += &row(&[&ent("Q2"), "\"P828\"", &st("Q2-DDD"), &ent("Q8"), "\"power loss\"@en", "\"en\""]);
            t += &row(&[&ent("Q3"), "\"P31\"", &st("Q3-EEE"), &ent("Q7889"), "\"video game\"@en", "\"en\""]);
            return Ok(t);
        }
        let mut t = "?item\t?kind\t?text\t?lang\n".to_string();
        t += &row(&[&ent("Q174989"), "\"label\"", "\"file system\"@en", "\"en\""]);
        t += &row(&[&ent("Q1"), "\"label\"", "\"Ext4 (mul)\"@mul", "\"mul\""]);
        t += &row(&[&ent("Q1"), "\"label\"", "\"ext4\"@en", "\"en\""]);
        t += &row(&[&ent("Q1"), "\"alias\"", "\"fourth extended filesystem\"@en", "\"en\""]);
        t += &row(&[&ent("Q2"), "\"label\"", "\"file system corruption\"@mul", "\"mul\""]);
        t += &row(&[&ent("Q3"), "\"label\"", "\"Filesystem Quest\"@en", "\"en\""]);
        Ok(t)
    }
}

#[test]
fn fetches_once_compiles_offline_and_answers_with_statement_credit() {
    let root = std::env::temp_dir().join("peesoml_golden_wikidata");
    let _ = fs::remove_dir_all(&root);
    let roots = parse_roots("Q174989\tfile system\tinclude\t3\nQ7889\tvideo game\texclude\t0\n");
    let cache = Cache::new(&root.join("cache"));
    let mut ep = Fake { sent: 0 };
    let first = fetch(&roots, &cache, &mut ep).unwrap();
    assert_eq!((first.items, first.queries_sent, first.excluded), (4, 7, 1));
    let again = fetch(&roots, &cache, &mut ep).unwrap();
    assert_eq!((again.queries_sent, ep.sent), (0, 7), "a cached query is never sent again");
    assert!(fs::read_to_string(cache.path("manifest.tsv")).unwrap().lines().count() == 7);

    // A root whose label does not match is refused.
    let wrong = parse_roots("Q174989\toperating system\tinclude\t0\n");
    assert!(fetch(&wrong, &Cache::new(&root.join("other")), &mut ep).is_err());

    let image = root.join("wikidata.hdc");
    let st = compile(&root.join("cache"), &roots, &image).unwrap();
    let links = fs::read_to_string(format!("{}.sitelinks", image.display())).unwrap();
    assert_eq!((st.sitelinks, links.trim_end().split('\t').skip(1).collect::<Vec<_>>()), (1, vec!["Q1", "Ext4"]), "the English Wikipedia sitelink is kept");
    assert_eq!(st.excluded_items, 1, "the video game is left out");
    assert_eq!((st.aliases, st.per_relation["IsA"], st.per_relation["Causes"], st.per_relation["UsedFor"]), (1, 1, 1, 1));
    let names = fs::read_to_string(format!("{}.names", image.display())).unwrap();
    assert!(!names.contains("filesystem quest"));
    assert!(fs::read_to_string(format!("{}.source", image.display())).unwrap().contains("license = CC0 1.0"));

    let templates = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/answer.lang");
    let sources = Sources { wikidata: vec![image.clone()], ..Sources::default() };
    let mut a = Answerer::open_sources(&sources, &templates, &root.join("personal.hdc"), Config::default()).unwrap();
    let r = a.answer("what is ext4?").unwrap();
    assert!(r.text.contains("file system"), "{}", r.text);
    // P31 and P279 to the same class are one fact crediting both statements.
    assert_eq!(r.facts[0].credits, vec!["Wikidata (CC0 1.0) [Q1 P31 statement Q1$AAA; Q1 P279 statement Q1$BBB]".to_string()]);
    let r = a.answer("what does power loss cause?").unwrap();
    assert!(r.text.contains("file system corruption"), "{}", r.text);
    assert!(r.facts[0].credits[0].contains("Q2 P828 statement Q2$DDD"));
    let r = a.answer("what is ext4 used for?").unwrap();
    assert!(r.text.contains("storing files"), "{}", r.text);
    let r = a.answer("what is fourth extended filesystem?").unwrap();
    assert!(r.text.contains("ext4"), "{}", r.text);
}
