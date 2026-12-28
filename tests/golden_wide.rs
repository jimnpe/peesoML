//! The wide Wikidata import end to end with a fake query service: every answer is cached and a
//! stopped fetch goes on where it was, the almanac builds offline, and chat answers from it with
//! the statement each fact came from. Made-up names only.

use std::fs;
use std::io;

use answer::{Answerer, Config, Sources, Tier};
use wikidata::fetch::{Cache, Endpoint};
use almanac::Never;
use wikidata::{wide, wide_build};

/// Answers with the rows of the first slice, and stops working after `left` queries.
struct Fake {
    sent: usize,
    left: usize,
}

fn ent(q: &str) -> String {
    format!("<http://www.wikidata.org/entity/{q}>")
}

fn table(rows: &[Vec<String>]) -> String {
    std::iter::once("?header".to_string()).chain(rows.iter().map(|r| r.join("\t"))).map(|l| l + "\n").collect()
}

/// (item, language links, name, other name, kind)
const ITEMS: [(&str, &str, &str, &str, &str); 33] = [
    // A team, a bank made by law, a holy text, a people and a town, a farm's child, unnamed founders.
    ("Q40", "60", "Daxton Wugs", "", "Q911"),
    ("Q41", "60", "Blicket Bank", "", "Q912"),
    ("Q42", "60", "Song of Dax", "", "Q913"),
    ("Q43", "90", "Feps", "Fep", "Q914"),
    ("Q44", "60", "Fep", "", "Q901"),
    ("Q45", "60", "Half Works", "", "Q903"),
    ("Q46", "60", "Cy Blick", "", "Q5"),
    // Gone countries, a mapmaker, a genre, a rival founder, a union of states, and two towns.
    ("Q20", "60", "Old Zorbia", "", "Q908"),
    ("Q21", "60", "Wugmap", "", "Q909"),
    ("Q22", "60", "Wugcore", "", "Q910"),
    ("Q23", "60", "Dax Falls", "", "Q901"),
    ("Q24", "60", "Dax Falls", "", "Q901"),
    ("Q25", "60", "League of Wug", "", "Q903"),
    ("Q26", "60", "Bo Dax", "", "Q5"),
    ("Q27", "60", "Lu Dax", "", "Q5"),
    ("Q28", "60", "Twin Works", "", "Q903"),
    ("Q15", "60", "Storm Sea", "", "Q904"),
    ("Q12", "60", "Dax Corps", "", "Q903"),
    ("Q13", "60", "Wug Dance", "", "Q907"),
    ("Q14", "400", "Storm Sea", "", "Q905"),
    ("Q10", "60", "Upper Dax", "", "Q901"),
    ("Q11", "60", "Storyville", "", "Q906"),
    ("Q1", "60", "Zorbia", "Zorbian Republic", "Q6256"),
    ("Q2", "60", "Daxton", "", "Q901"),
    ("Q3", "60", "Ada Blick", "A. B. Blick", "Q5"),
    ("Q4", "60", "To Wug a Dax", "", "Q902"),
    ("Q5000", "60", "Mo Blicket", "", "Q5"),
    ("Q6", "60", "Tim Young", "", "Q5"),
    ("Q7", "60", "Wug Works", "", "Q903"),
    ("Q8", "60", "Zorbia", "", "Q904"),
    ("Q9", "60", "Sir Dax", "", "Q905"),
    // Born in 1935 and died: one with a birthplace, one without.
    ("Q5001", "60", "Lu Wugson", "", "Q5"),
    ("Q5002", "60", "Pim Wugson", "", "Q5"),
];
const VALUES: [(&str, &str, &str); 49] = [
    ("Q40", "P17", "Q1"), ("Q40", "P115", "Q710"), ("Q41", "P17", "Q1"), ("Q41", "P159", "Q2"), ("Q41", "P112", "Q3"), ("Q42", "P50", "Q3"),
    ("Q44", "P17", "Q1"), ("Q44", "P131", "Q10"), ("Q45", "P112", "Q3"), ("Q45", "P112", "Q26"), ("Q45", "P112", "Q799"), ("Q46", "P19", "Q711"),
    ("Q20", "P36", "Q2"), ("Q20", "P17", "Q20"), ("Q20", "P30", "Q701"), ("Q21", "P50", "Q3"),
    ("Q23", "P131", "Q10"), ("Q23", "P17", "Q1"), ("Q24", "P131", "Q703"), ("Q24", "P17", "Q1"),
    ("Q23", "P112", "Q3"), ("Q23", "P112", "Q26"), ("Q25", "P112", "Q1"), ("Q25", "P112", "Q20"),
    ("Q28", "P112", "Q3"), ("Q28", "P112", "Q26"), ("Q26", "P19", "Q23"), ("Q28", "P112", "Q27"), ("Q10", "P36", "Q10"),
    ("Q13", "P17", "Q1"), ("Q12", "P17", "Q3"), ("Q15", "P17", "Q1"),
    ("Q13", "P50", "Q3"),
    ("Q10", "P131", "Q703"), ("Q11", "P17", "Q1"), ("Q10", "P17", "Q1"),
    ("Q1", "P36", "Q2"), ("Q8", "P36", "Q700"), ("Q1", "P17", "Q1"), ("Q1", "P30", "Q701"), ("Q2", "P17", "Q1"), ("Q2", "P131", "Q10"),
    ("Q3", "P19", "Q2"), ("Q4", "P50", "Q3"), ("Q7", "P112", "Q3"), ("Q5000", "P19", "Q2"), ("Q6", "P19", "Q2"), ("Q7", "P17", "Q1"),
    ("Q5001", "P19", "Q2"),
];
const DATES: [(&str, &str, &str, &str); 21] = [
    ("Q46", "P570", "1900-01-01", "9"),
    ("Q20", "P576", "1950-01-01", "9"), ("Q22", "P571", "1988-01-01", "9"), ("Q28", "P571", "1920-01-01", "9"), ("Q27", "P569", "1960-01-01", "9"),
    ("Q26", "P569", "1880-01-01", "9"), ("Q26", "P570", "1940-01-01", "9"), ("Q21", "P571", "1539-01-01", "9"),
    ("Q12", "P571", "1775-11-10", "11"), ("Q12", "P571", "1798-07-11", "11"),
    ("Q3", "P569", "1867-11-07", "11"), ("Q3", "P570", "1934-07-04", "11"), ("Q5000", "P569", "1980-05-06", "11"), ("Q6", "P569", "2015-05-06", "11"),
    ("Q7", "P571", "1898-01-01", "9"), ("Q9", "P569", "1500-01-01", "9"), ("Q1", "P571", "1901-01-01", "9"),
    ("Q5001", "P569", "1935-03-02", "11"), ("Q5001", "P570", "2001-05-06", "11"), ("Q5002", "P569", "1935-03-02", "11"), ("Q5002", "P570", "2001-05-06", "11"),
];

impl Endpoint for Fake {
    fn query(&mut self, q: &str) -> io::Result<String> {
        if self.sent == self.left {
            return Err(io::Error::other("HTTP 502"));
        }
        self.sent += 1;
        // One slice is too big to answer whole; in parts, each item comes once.
        let last = q.split("IN (\"").nth(1).filter(|_| q.contains("STRLEN")).map(|d| [&d[..1], &d[5..6]]);
        if q.contains(" 60 ") && q.contains("rdfs:label ?text") && last.is_none() {
            return Err(io::Error::new(io::ErrorKind::TimedOut, "ran out of time"));
        }
        let st = |i: &str, p: &str| format!("<http://www.wikidata.org/entity/statement/{i}-{p}>");
        if q.contains("?wider_name") {
            let around = [("Q710", "stadium", "Q2", "Daxton", "Upper Dax"), ("Q711", "farm", "Q704", "Little Dax", "Greater Dax")];
            return Ok(table(&around.map(|a| vec![ent(a.0), format!("\"{}\"@en", a.1), ent(a.2), format!("\"{}\"@en", a.3), format!("\"{}\"@en", a.4)])));
        }
        if q.contains("VALUES ?item {") {
            let names = [("Q700", "Blickville"), ("Q701", "Wugland"), ("Q703", "Greater Dax"), ("Q906", "fictional town"), ("Q907", "ballet"), ("Q904", "province"), ("Q901", "town"), ("Q908", "historical country"), ("Q909", "map"), ("Q910", "music genre"), ("Q710", "Wug Field"), ("Q711", "Blick Farm"), ("Q911", "American football team"), ("Q912", "central bank"), ("Q913", "religious text"), ("Q914", "ethnic group")];
            assert!(!q.contains("wd:Q3 "), "an item that has a name is not asked for again");
            return Ok(table(&names.map(|(i, n)| vec![ent(i), format!("\"{n}\"@en"), "\"en\"".into()])));
        }
        if !q.contains(" 60 ") {
            return Ok(table(&[]));
        }
        let item = |v: &(&str, &str, &str)| {
            let id = if v.1 == "P112" { format!("P112-{}", v.2) } else { v.1.into() };
            vec![ent(v.0), format!("\"{}\"", v.1), st(v.0, &id), ent(v.2)]
        };
        Ok(table(&if q.contains("rdfs:label ?text") {
            ITEMS.iter().filter(|i| last.is_some_and(|l| l.contains(&&i.0[i.0.len() - 1..]))).map(|i| vec![ent(i.0), i.1.into(), format!("\"{}\"@en", i.2), "\"en\"".into()]).collect::<Vec<_>>()
        } else if q.contains("skos:altLabel") {
            ITEMS.iter().filter(|i| !i.3.is_empty()).map(|i| vec![ent(i.0), i.1.into(), format!("\"{}\"@en", i.3), "\"en\"".into()]).collect()
        } else if q.contains("pq:P582 ") {
            vec![]
        } else if q.contains("pq:P3831") {
            // Every founder has a source but one, whose town has a sourced founder too.
            VALUES.iter().filter(|v| v.1 == "P112").map(|v| vec![ent(v.0), format!("<http://www.wikidata.org/entity/statement/{}-P112-{}>", v.0, v.2), String::new(), if (v.0, v.2) == ("Q23", "Q26") { "0" } else { "1" }.into()]).collect()
        } else if q.contains("p:P31 ") {
            ITEMS.iter().map(|i| item(&(i.0, "P31", i.4))).collect()
        } else if ["P569", "P571", "P576"].iter().any(|p| q.contains(&format!("p:{p} "))) {
            let calendar = ent("Q1985727");
            DATES.iter().filter(|d| q.contains(&format!("p:{} ", d.1))).map(|d| vec![ent(d.0), format!("\"{}\"", d.1), st(d.0, d.1), format!("\"{}T00:00:00Z\"^^<http://www.w3.org/2001/XMLSchema#dateTime>", d.2), d.3.into(), calendar.clone()]).collect()
        } else if q.contains("p:P1082 ") {
            [("1000", "1990"), ("2103778.0", "2023")].map(|(n, y)| vec![ent("Q2"), st("Q2", y), n.into(), format!("\"{y}-01-01T00:00:00Z\"^^<x>")]).to_vec()
        } else {
            VALUES.iter().filter(|v| q.contains(&format!("p:{} ", v.1))).map(item).collect()
        }))
    }
}

#[test]
fn fetches_resumes_builds_and_answers() {
    let root = std::env::temp_dir().join(format!("peesoml_golden_wide_{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let cache = Cache::new(&root.join("cache"));
    // The service breaks off: what was answered is kept, and the next run asks only for the rest.
    let mut ep = Fake { sent: 0, left: 100 };
    assert!(wide::fetch(&cache, &mut ep).is_err());
    let mut ep = Fake { sent: 0, left: usize::MAX };
    let (sent, cached) = wide::fetch(&cache, &mut ep).unwrap();
    assert_eq!((cached, sent + 5), (100, ep.sent), "one query was asked again in five parts");
    assert_eq!(wide::fetch(&cache, &mut Fake { sent: 0, left: 0 }).unwrap(), (0, sent + cached));

    let file = root.join("world.almanac");
    let st = wide_build::compile(&root.join("cache"), &file, &Never::read("Q30\tnobody")).unwrap();
    assert!(st.missing.is_empty(), "{:?}", st.missing);
    assert_eq!((st.under_18, st.year_only, st.odd_countries), (1, 2, 2));
    let held: Vec<&str> = st.held.iter().map(|h| h[3].as_str()).collect();
    assert_eq!(held, ["no source, and another founder has one", "a founding member", "a founding member", "not alive when it was founded", "made by a law or a government", "not every founder has a name here", "not every founder has a name here"]);
    let text = fs::read_to_string(&file).unwrap();
    assert!(!text.contains("2015") && !text.contains("May 1980"), "nothing on a child, no birthday of a living person");

    let sources = Sources { almanacs: vec![file], ..Sources::default() };
    let mut a = Answerer::open_sources(&sources, std::path::Path::new("../../data/answer.lang"), &root.join("personal.hdc"), Config::default()).unwrap();
    let mut wrong = Vec::new();
    for (q, want) in [
        ("Who wrote To Wug a Dax?", "To Wug a Dax was written by Ada Blick."),
        ("What did Ada Blick write?", "Works by Ada Blick include To Wug a Dax. Ada Blick is traditionally credited with Song of Dax."),
        ("What is the capital of the Zorbian Republic?", "The capital of Zorbia is Daxton."),
        ("What is the capital of Zorbia?", "More than one has that name. Do you mean Zorbia (country) or Zorbia (province)?"),
        ("the province", "The capital of Zorbia is Blickville."),
        ("Which country is Daxton the capital of?", "Daxton is the capital of Zorbia, and was the capital of Old Zorbia."),
        ("What is the capital of Old Zorbia?", "The capital of Old Zorbia was Daxton."),
        ("Where is Old Zorbia?", "Old Zorbia was in Wugland."),
        ("Who wrote Wugmap?", "Wugmap was made by Ada Blick."),
        ("Where are the Daxton Wugs?", "The Daxton Wugs play home games at Wug Field, Daxton, Upper Dax, Greater Dax, Zorbia."),
        ("Where is Blicket Bank?", "Blicket Bank is based in Daxton, Upper Dax, Greater Dax, Zorbia."),
        ("Who wrote Song of Dax?", "Song of Dax is traditionally attributed to Ada Blick."),
        ("What state is Fep in?", "Fep is in Upper Dax, Greater Dax, Zorbia."),
        ("Where is the Zorbia?", "Zorbia is in Wugland."),
        ("How many people live in Daxton?", "Daxton had 2,103,778 people in 2023."),
        ("Where is Daxton?", "Daxton is in Upper Dax, Greater Dax, Zorbia."),
        ("What state is Daxton in?", "Daxton is in Upper Dax, Greater Dax, Zorbia."),
        ("Where did Upper Dax take place?", "Upper Dax took place in Greater Dax, Zorbia."),
        ("where is the zorbian republic", "Zorbia is in Wugland."),
    ] {
        let said = a.answer(q).unwrap().text;
        if said != want {
            wrong.push(format!("{q}\n  {said}\n  {want}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    let credit = a.answer("Where did you learn that?").unwrap().text;
    assert!(credit.contains("Wikidata (CC0 1.0)") && credit.contains("Q1 P30 statement Q1$P30"), "{credit}");
    for q in ["Where is Fep?", "Who founded Blicket Bank?", "Who founded Half Works?", "Who founded the League of Wug?", "What is the capital of Upper Dax?", "Where was Mo Blicket born?", "When was Tim Young born?", "When was Zorbia founded?", "When was Sir Dax born?", "Who wrote Zorbia?", "When was Nobody Known born?", "Where is the wug?", "Where is Storyville?", "Who wrote Wug Dance?", "Where is Storm Sea?", "Where is Dax Corps?", "Where did Wug Works take place?", "What county is Daxton in?", "When was Wug Works created?", "When was Dax Corps established?",
        // Deaths, founders and dates of beginning aren't told from Wikidata (`almanac::untold`).
        "When did A. B. Blick die?", "Who founded Wug Works?", "When was Wugmap founded?", "When was Wugcore created?", "Who founded Twin Works?", "What did Bo Dax found?", "Who founded Dax Falls?",
        // Nor births or birthplaces.
        "When was Ada Blick born?", "When was Mo Blicket born?", "When was Lu Wugson born?", "Where was Ada Blick born?", "Where was Cy Blick born?", "Where was Bo Dax born?", "Where was Lu Wugson born?", "When did Lu Wugson die?",
        // Understood, but not told from Wikidata either.
        "When was Wugmap built?", "When was Wugmap painted?", "What year was To Wug a Dax written?"] {
        let r = a.answer(q).unwrap(); assert_eq!(r.tier, Tier::DontKnow, "{q} {}", r.text);
    }
    // Where a living person was born is never looked up: a death that isn't told still counts.
    for (q, private) in [("Where was Mo Blicket born?", true), ("Where was Lu Wugson born?", false), ("Where was Pim Wugson born?", false)] {
        let r = a.answer(q).unwrap();
        assert_eq!(a.target(q, &r) == answer::research::Target::Private, private, "{q}");
    }
    // What isn't told can be looked up.
    let r = a.answer("When was Wugmap built?").unwrap();
    assert!(matches!(a.target("When was Wugmap built?", &r), answer::research::Target::Name { name, .. } if name == "wugmap"));
    // What the user said comes first.
    a.answer("Remember that Wug Works was founded in 1777").unwrap();
    assert!(a.answer("When was Wug Works founded?").unwrap().text.contains("1777"));
    fs::remove_dir_all(&root).unwrap();
}
