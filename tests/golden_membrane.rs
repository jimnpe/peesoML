//! The solar graph end to end with a fake query service and a small gazetteer file: labels are
//! checked, a cached query is never sent again, numbers are converted or dropped, IDs from other
//! catalogues stay out of everything but `.key`, and every fact keeps its credit.

use std::fs;
use std::io;
use std::path::PathBuf;

use peeso_membrane::fetch::fetch;
use peeso_membrane::image::Source;
use peeso_membrane::props::PROPERTIES;
use peeso_membrane::{solar_usgs, solar_wikidata};
use storage_mmap::{HdcMmap, Relation};
use wikidata::fetch::{Cache, Endpoint};
use wikidata::parse_roots;

struct Fake {
    sent: usize,
    wrong_label: bool,
}

fn ent(q: &str) -> String {
    format!("<http://www.wikidata.org/entity/{q}>")
}

fn table(rows: &[&[&str]]) -> String {
    let q = |c: &&str| if c.starts_with('Q') && !c.contains('-') { ent(c) } else if c.starts_with('Q') { format!("<http://www.wikidata.org/entity/statement/{c}>") } else { format!("\"{c}\"") };
    std::iter::once("?header\n".to_string()).chain(rows.iter().map(|r| r.iter().map(q).collect::<Vec<_>>().join("\t") + "\n")).collect()
}

impl Endpoint for Fake {
    fn query(&mut self, q: &str) -> io::Result<String> {
        self.sent += 1;
        Ok(if q.contains("?p rdfs:label") {
            let label = |l: &str| if self.wrong_label && l == "radius" { "length".to_string() } else { l.to_string() };
            std::iter::once("?p\t?l\n".to_string()).chain(PROPERTIES.iter().map(|p| format!("{}\t\"{}\"@en\n", ent(p.0), label(p.1)))).collect()
        } else if q.contains("LIMIT 1") && q.contains("?label") {
            table(&[&["natural satellite"]])
        } else if q.contains("wdt:P376") {
            table(&[&["Q3"]])
        } else if q.contains("wdt:P31 wd:Q3863") {
            table(&[])
        } else if q.contains("SELECT DISTINCT") {
            table(&[&["Q1"], &["Q2"]])
        } else if q.contains("skos:altLabel") {
            table(&[&["Q1", "label", "Titan", "en"], &["Q2", "label", "Saturn", "mul"], &["Q3", "label", "Menrva", "en"], &["Q1", "alias", "Saturn VI", "en"]])
        } else if q.contains("quantityAmount") {
            table(&[&["Q1", "P2386", "Q1-D", "5150000", "Q11573"], &["Q1", "P2120", "Q1-R", "2575", "Q828224"], &["Q1", "P2120", "Q1-X", "3", "Q999"]])
        } else if q.contains("isLiteral") {
            table(&[&["Q3", "P2824", "Q3-K", "3864"], &["Q3", "P625", "Q3-P", "<http://www.wikidata.org/entity/Q1> Point(-87.2 19.7)"]])
        } else {
            table(&[&["Q1", "P397", "Q1-A", "Q2", "Saturn", "en"], &["Q2", "P398", "Q2-A", "Q1", "Titan", "en"], &["Q3", "P376", "Q3-A", "Q1", "Titan", "en"]])
        })
    }
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("peeso_membrane_{name}"));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

const SOURCE: Source = Source { dataset: "d", license: "l", url: "u", fetched: "f", note: "n" };

#[test]
fn wikidata_part_is_cached_credited_and_blind_to_the_key() {
    let dir = scratch("wikidata");
    let roots = parse_roots("Q2537\tnatural satellite\tinclude\t5\n");
    let mut ep = Fake { sent: 0, wrong_label: false };
    assert_eq!(fetch(&roots, &Cache::new(&dir), &mut ep).unwrap(), 3);
    let sent = ep.sent;
    fetch(&roots, &Cache::new(&dir), &mut ep).unwrap();
    assert_eq!(ep.sent, sent, "a cached query is never sent again");
    assert!(fetch(&roots, &Cache::new(&dir.join("other")), &mut Fake { sent: 0, wrong_label: true }).is_err());

    let (g, st) = solar_wikidata::build(&dir).unwrap();
    assert_eq!((st.items, st.units_dropped["radius in Q999"]), (3, 1));
    let n: Vec<_> = g.numbers.iter().map(|n| (n.measure.as_str(), n.value, n.unit.as_str())).collect();
    assert_eq!(n, vec![("diameter", 5150.0, "km"), ("radius", 2575.0, "km"), ("longitude", 272.8, "deg"), ("latitude", 19.7, "deg")]);

    let out = dir.join("solar-wikidata.hdc");
    g.write(&out, &SOURCE).unwrap();
    let side = |ext: &str| fs::read_to_string(format!("{}.{ext}", out.display())).unwrap();
    let image = HdcMmap::open(&out).unwrap();
    let relations: Vec<String> = side("relations").lines().map(str::to_string).collect();
    assert_eq!((relations.len(), side("edgecredits").lines().count()), (image.edges().len(), image.edges().len()));
    let orbits = relations.iter().position(|r| r == "Orbits").unwrap();
    assert_eq!(image.edges()[orbits].relation(), Relation::RelatedTo);
    // Both directions of the same fact are one edge with both credits.
    assert_eq!(side("edgecredits").lines().nth(orbits), Some("Q1 P397 statement Q1$A; Q2 P398 statement Q2$A"));
    assert!(side("key").contains("\tusgs\t3864"));
    for ext in ["names", "relations", "edgecredits", "numbers", "source"] {
        assert!(!side(ext).contains("3864"), "the answer key leaked into .{ext}");
    }
}

#[test]
fn usgs_part_keeps_both_figures_of_an_entry_listed_twice() {
    let dir = scratch("usgs");
    let mark = |name: &str, id: u32, km: &str, approval: &str| {
        let f = |k: &str, v: &str| format!("<SimpleData name=\"{k}\">{v}</SimpleData>");
        format!(
            "<Placemark><name>{name}</name>{}{}{}{}{}{}{}</Placemark>",
            f("clean_name", name), f("diameter", km), f("center_lon", "10"), f("center_lat", "-3"), f("type", "Crater, craters"), f("approval", approval),
            f("link", &format!("http://planetarynames.wr.usgs.gov/Feature/{id}"))
        )
    };
    let kml = mark("Kunisada", 1, "241.45", "Adopted by IAU") + &mark("Kunisada", 1, "241.0", "Adopted by IAU") + &mark("Old", 2, "5", "Dropped");
    fs::write(dir.join("MERCURY_nomenclature_center_pts.kml"), kml).unwrap();
    let bodies = solar_usgs::parse_bodies("MERCURY\tMercury\n");
    let (g, st) = solar_usgs::build(&dir, &bodies).unwrap();
    assert_eq!((st.features, st.listed_twice, st.not_adopted, g.key.len()), (1, 1, 1, 1));
    let km: Vec<f64> = g.numbers.iter().filter(|n| n.measure == "diameter").map(|n| n.value).collect();
    assert_eq!(km, vec![241.45, 241.0]);
    assert!(g.numbers.iter().all(|n| n.credit.ends_with("/Feature/1")));
    assert!(solar_usgs::build(&dir, &solar_usgs::parse_bodies("VENUS\tVenus\n")).is_err(), "a missing body is an error");
}

/// Small stand-ins for peesoML's own sources, and a made-up personal memory lying next to them.
#[test]
fn own_sources_link_by_their_ids_and_personal_memories_stay_out() {
    use flate2::{Compression, write::GzEncoder};
    use peeso_membrane::own_cmd::{Paths, run};
    use std::io::Write;

    let dir = scratch("own");
    let gz = |name: &str, text: &str| {
        let mut w = GzEncoder::new(fs::File::create(dir.join(name)).unwrap(), Compression::fast());
        w.write_all(text.as_bytes()).unwrap();
        w.finish().unwrap();
        dir.join(name)
    };
    let put = |name: &str, text: &str| {
        let path = dir.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, text).unwrap();
        path
    };
    let link = |from: &str, to: &str| format!("/a/x\t/r/ExternalURL\t{from}\t{to}\t{{\"dataset\": \"/d/test\"}}\n");
    let wn = "http://wordnet-rdf.princeton.edu/wn31";
    let dump = gz("dump.csv.gz", &(link("/c/en/mouse/n/wn/animal", &format!("{wn}/100000001-n"))
        + &link("/c/en/mouse", "http://wikidata.dbpedia.org/resource/Q2")
        + &link("/c/en/nic", "http://wikidata.dbpedia.org/resource/Q4")
        + &link("/c/fr/souris", "http://wikidata.dbpedia.org/resource/Q2")
        + "/a/y\t/r/IsA\t/c/en/mouse\t/c/en/animal\t{}\n"));
    let links = dir.join("links.tsv");
    assert_eq!(peeso_membrane::own::conceptnet_links(&dump, &links).unwrap(), 3);
    let xml = gz("wn.xml.gz", "<Lemma writtenForm=\"mouse\" partOfSpeech=\"n\"/>\n<Sense id=\"a\" synset=\"oewn-00000001-n\"/>\n<Sense id=\"b\" synset=\"oewn-00000002-n\"/>\n<Synset id=\"oewn-00000001-n\" ili=\"i1\">\n<Definition>a small rodent</Definition>\n<Synset id=\"oewn-00000002-n\" ili=\"i2\">\n<Definition>a pointing device</Definition>\n");
    put("cache/labels-v2/00000.tsv", &table(&[&["Q2", "label", "mouse", "en"], &["Q3", "label", "Mouse", "en"], &["Q4", "label", "network interface controller", "en"], &["Q4", "alias", "NIC", "en"]]));
    put("cache/keys/P8814.tsv", &table(&[&["Q2", "Q2-S", "00000001-n"]]));
    put("cache/keys/P5063.tsv", &table(&[&["Q3", "Q3-S", "i2"], &["Q4", "Q4-S", "i999"]]));
    // Made up. Nothing reads it, so it can't reach a pair file.
    put("personal.hdc.records", "my sister Zelmira keeps her mouse in the attic\n");
    let paths = Paths {
        conceptnet_links: links,
        conceptnet_names: put("conceptnet.hdc.names", "1\tmouse\tmouse\n2\tnic\tnic\n"),
        dictionary_xml: xml,
        dictionary: put("english.dict", "#credit\tx\nmouse\tnoun\t9\ta small rodent\nmouse\tnoun\t2\ta pointing device\n"),
        wikidata_cache: dir.join("cache"),
        almanac: put("world.almanac", "#credit\tx\n"),
        pack: put("facts.txt", "# c\nrouter | IsA | network device\n"),
        drives: put("observed.tsv", "# c\nst4000: pending sectors (smart 197) 1\t3\n"),
        out: dir.join("pairs"),
    };
    run(&paths, 7).unwrap();
    let read = |name: &str| fs::read_to_string(dir.join(format!("pairs/{name}.pairs.tsv"))).unwrap();
    let rows = |name: &str| -> Vec<Vec<String>> { read(name).lines().skip(1).map(|l| l.split('\t').skip(1).take(3).map(str::to_string).collect()).collect() };
    assert_eq!(rows("conceptnet-to-dictionary"), [["shared name", "/c/en/mouse/n/wn/animal", "00000001-n"]]);
    assert_eq!(rows("conceptnet-to-wikidata"), [["shared name", "/c/en/mouse", "Q2"], ["different, known as other name", "/c/en/nic", "Q4"]]);
    assert_eq!(rows("wikidata-to-dictionary"), [["shared name", "Q2", "00000001-n"], ["shared name", "Q3", "00000002-n"]], "an unknown interlingual ID gives no pair");
    for f in fs::read_dir(dir.join("pairs")).unwrap() {
        assert!(!fs::read_to_string(f.unwrap().path()).unwrap().contains("Zelmira"));
    }
}
