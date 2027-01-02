//! An almanac: dates, places, counts and makers of well-known people, places, organisations and
//! works. One file, made by the `wikidata` crate, then only read: a lookup is a binary search in
//! the mapped text, so nothing is loaded.
//!
//! File format (UTF-8), after a `#credit<TAB><name and licence>` line, sorted by [`key`]:
//! - an item: `key<TAB>=<TAB>item ID<TAB>language links<TAB>name<TAB>kind<TAB>sort`, then one cell per
//!   fact, `property|value|statement ID` and, where they apply, `|was`, `|with <the others>` and `|as <sort>`;
//! - another name of an item: `key<TAB>><TAB>item ID<TAB>key of its name`.

pub mod key;
pub mod never;
pub mod sort;
mod untold;
pub mod when;

use std::io;
use std::path::Path;

use storage_mmap::SortedLines;

pub use key::key;
pub use never::Never;
pub use sort::Sort;

/// What a fact says about its item. The stored name is what [`Prop::name`] gives.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Prop {
    Born,
    Died,
    BornIn,
    /// When it began: founded, built, made, written. Never from Wikidata (`UNTOLD`).
    Founded,
    Founder,
    /// The other way round: what this person founded.
    Started,
    Author,
    /// The other way round: what this person wrote.
    Wrote,
    Capital,
    CapitalOf,
    /// `number` or `number;year counted`.
    People,
    /// The area, then the country: one cell each.
    In,
}

const NAMES: [(Prop, &str); 12] = [
    (Prop::Born, "born"),
    (Prop::Died, "died"),
    (Prop::BornIn, "born_in"),
    (Prop::Founded, "founded"),
    (Prop::Founder, "founder"),
    (Prop::Started, "started"),
    (Prop::Author, "author"),
    (Prop::Wrote, "wrote"),
    (Prop::Capital, "capital"),
    (Prop::CapitalOf, "capital_of"),
    (Prop::People, "people"),
    (Prop::In, "in"),
];

impl Prop {
    pub fn name(self) -> &'static str {
        NAMES.iter().find(|n| n.0 == self).expect("every property is listed").1
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Fact {
    pub prop: Prop,
    pub value: String,
    /// `P569 statement Q42$…`: where to check it.
    pub source: String,
    /// True once, no longer: the thing itself, the other end or the statement has ended.
    pub was: bool,
    /// Who else founded it, for what someone founded: all of them.
    pub with: Vec<String>,
    /// For what someone founded or made: the sort of thing it is.
    pub sort: Sort,
    /// What the page's box calls a date ("Incorporated"); said with it.
    pub label: String,
}

impl Fact {
    pub fn new(prop: Prop, value: &str, source: &str) -> Self {
        Self { prop, value: value.into(), source: source.into(), was: false, with: Vec::new(), sort: Sort::default(), label: String::new() }
    }

    fn parse(cell: &str) -> Option<Self> {
        let mut p = cell.split('|');
        let (name, value, source) = (p.next()?, p.next()?, p.next()?);
        let mut out = Self::new(NAMES.iter().find(|n| n.1 == name)?.0, value, source);
        for note in p {
            match note {
                "was" => out.was = true,
                other => match (other.strip_prefix("with "), other.strip_prefix("label ")) {
                    (Some(who), _) => out.with = who.split("; ").map(str::to_string).collect(),
                    (_, Some(label)) => out.label = label.into(),
                    _ => out.sort = Sort::read(other.strip_prefix("as ").unwrap_or("")),
                },
            }
        }
        Some(out)
    }

    fn cell(&self) -> String {
        let clean = |s: &str| clean(s).replace('|', "/");
        let mut out = format!("{}|{}|{}", self.prop.name(), clean(&self.value), clean(&self.source));
        out += if self.was { "|was" } else { "" };
        if !self.with.is_empty() {
            out += &format!("|with {}", self.with.iter().map(|w| clean(w).replace("; ", ", ")).collect::<Vec<_>>().join("; "));
        }
        if self.sort != Sort::default() {
            out += &format!("|as {}", self.sort.name());
        }
        if !self.label.is_empty() {
            out += &format!("|label {}", clean(&self.label));
        }
        out
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Item {
    pub id: String,
    /// How many Wikipedias and sister sites have a page on it: how well known it is.
    pub links: u32,
    pub name: String,
    /// What it is, in Wikidata's words ("sovereign state").
    pub kind: String,
    /// Which verbs fit it.
    pub sort: Sort,
    pub facts: Vec<Fact>,
}

impl Item {
    fn parse(line: &str) -> Option<Self> {
        let mut c = line.split('\t').skip(2);
        let (id, links, name, kind, sort) = (c.next()?, c.next()?.parse().ok()?, c.next()?, c.next()?, c.next()?);
        let facts = c.filter_map(Fact::parse).collect();
        Some(Self { id: id.into(), links, name: name.into(), kind: kind.into(), sort: Sort::read(sort), facts })
    }

    /// The item's line in the file.
    pub fn row(&self) -> String {
        let mut out = format!("{}\t=\t{}\t{}\t{}\t{}\t{}", key(&self.name), self.id, self.links, clean(&self.name), clean(&self.kind), self.sort.name());
        for f in &self.facts {
            out += &format!("\t{}", f.cell());
        }
        out
    }

    /// The line that makes `alias` another name of this item.
    pub fn alias_row(&self, alias: &str) -> String {
        format!("{}\t>\t{}\t{}", key(alias), self.id, key(&self.name))
    }

    /// The facts that are told: never one from Wikidata that isn't (`Fact::is_untold`), which
    /// older files still hold.
    pub fn of(&self, prop: Prop) -> Vec<&Fact> {
        self.facts.iter().filter(|f| f.prop == prop && !f.is_untold()).collect()
    }

    /// Every fact, told or not: only for checks that say nothing of it, such as whether someone
    /// has died.
    pub fn known(&self, prop: Prop) -> Vec<&Fact> {
        self.facts.iter().filter(|f| f.prop == prop).collect()
    }
}

fn clean(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The whole file from its rows.
pub fn to_text(credit: &str, notes: &[String], mut rows: Vec<String>) -> String {
    rows.retain(|r| !r.starts_with(['\t', '#']));
    let first = |r: &String| r.split('\t').next().unwrap_or_default().to_string();
    rows.sort_by(|a, b| first(a).cmp(&first(b)).then_with(|| a.cmp(b)));
    rows.dedup();
    let notes: String = notes.iter().map(|n| format!("# {n}\n")).collect();
    format!("#credit\t{credit}\n{notes}{}\n", rows.join("\n"))
}

pub struct Almanac {
    lines: SortedLines,
    pub credit: String,
}

impl Almanac {
    pub fn open(path: &Path) -> io::Result<Self> {
        let lines = SortedLines::open(path)?;
        Ok(Self { credit: lines.credit.clone(), lines })
    }

    fn lines(&self, key: &str) -> Vec<&str> {
        self.lines.equal(key, str::to_string)
    }

    /// Every item with exactly this name or other name and how well known it is, best first. An
    /// item known by another name counts half as much as one that is called this ("Georgia" the
    /// country before a ship).
    pub fn find(&self, name: &str) -> Vec<(u32, Item)> {
        // Keys have no "+", but "Disney" isn't what Disney+ is called.
        let plus = |n: &str| n.contains('+');
        let mut found: Vec<(u32, Item)> = Vec::new();
        for line in self.lines(&key(name)) {
            let c: Vec<&str> = line.split('\t').collect();
            let item = match c[..] {
                [_, "=", ..] => Item::parse(line).map(|i| (if plus(name) == plus(&i.name) { i.links * 2 } else { i.links }, i)),
                [_, ">", id, target] => self.lines(target).into_iter().filter(|l| l.split('\t').nth(1) == Some("=")).filter_map(Item::parse).find(|i| i.id == id).map(|i| (i.links, i)),
                _ => None,
            };
            if let Some((weight, item)) = item
                && !found.iter().any(|(_, f)| f.id == item.id)
            {
                found.push((weight, item));
            }
        }
        found.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.id.cmp(&b.1.id)));
        found
    }
}

/// Names said with "the" in a sentence: "the United States", "the Netherlands".
pub fn with_the(name: &str) -> String {
    const LAST: [&str; 21] = ["territory", "building", 
        "states", "kingdom", "republic", "emirates", "islands", "union", "empire", "federation", "confederation", "caliphate", "sultanate", "khanate", "raj",
        "dynasty", "commonwealth", "antilles", "mandate", "protectorate", "countries",
    ];
    const ALONE: [&str; 9] = ["west bank", "gaza strip", "netherlands", "philippines", "bahamas", "gambia", "maldives", "seychelles", "comoros"];
    const FIRST: [&str; 34] = [
        "republic", "kingdom", "united", "democratic", "commonwealth", "district", "people's", "federation", "federal", "confederate", "duchy", "grand", "principality", "sultanate", "emirate", "union", "state", "colony", "isle", "free", "french",
        "order", "university", "battle", "treaty", "gulf", "bay", "statue", "church", "siege", "council", "tower", "book", "ministry",
    ];
    let first = name.split(' ').next().unwrap_or("");
    let low = first.to_lowercase();
    // "The Republic of Ireland", "the French Mandate for Syria".
    let long = [" of ", " for "].iter().any(|w| name.contains(w));
    let the = LAST.iter().any(|l| name.to_lowercase().strip_suffix(l).is_some_and(|rest| rest.ends_with(' '))) || ALONE.contains(&name.to_lowercase().as_str()) || long && FIRST.contains(&low.as_str());
    if the && low != "the" { format!("the {name}") } else { name.to_string() }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(id: &str, links: u32, name: &str, facts: &[(Prop, &str)]) -> Item {
        let fact = |f: &(Prop, &str)| Fact { was: true, with: vec!["Bo Dax".into(), "Lu Wug".into()], sort: Sort::Made, ..Fact::new(f.0, f.1, &format!("{id}$1")) };
        Item { id: id.into(), links, name: name.into(), kind: "thing".into(), sort: Sort::Emerged, facts: facts.iter().map(fact).collect() }
    }

    #[test]
    fn finds_items_by_any_name_the_best_known_first() {
        let items = [
            item("Q1", 40, "Zorbia", &[(Prop::Capital, "Wug City")]),
            item("Q2", 90, "Zorbia", &[(Prop::Capital, "Dax|ton"), (Prop::In, "Blick")]),
            item("Q3", 100, "Zorbia (ship)", &[]),
        ];
        let mut rows: Vec<String> = items.iter().map(Item::row).collect();
        rows.push(items[2].alias_row("Zórbia"));
        rows.push(items[2].alias_row("SS Zorbia"));
        let path = std::env::temp_dir().join(format!("peeso_almanac_{}", std::process::id()));
        std::fs::write(&path, to_text("Test (CC0 1.0)", &["a note".into()], rows)).unwrap();
        let a = Almanac::open(&path).unwrap();
        let ids = |n: &str| a.find(n).iter().map(|i| i.1.id.clone()).collect::<Vec<_>>();
        assert_eq!(a.credit, "Test (CC0 1.0)");
        assert_eq!(ids("the zorbia"), ["Q2", "Q3", "Q1"]);
        assert_eq!(ids("ss zorbia"), ["Q3"]);
        assert!(ids("zorb").is_empty() && ids("").is_empty());
        let first = &a.find("Zorbia")[0].1;
        let capital = first.of(Prop::Capital)[0];
        assert_eq!((capital.value.as_str(), capital.was, capital.with.join("+"), capital.sort, first.sort), ("Dax/ton", true, "Bo Dax+Lu Wug".into(), Sort::Made, Sort::Emerged));
        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn some_wikidata_facts_are_not_told_but_the_same_read_on_a_page_are() {
        let f = |p: Prop, source: &str| Fact::new(p, "x", source).is_untold();
        assert!(f(Prop::Founded, "P571 statement Q1$a") && f(Prop::Died, "P570 statement Q1$b") && f(Prop::Founder, "P112 statement Q1$c") && f(Prop::Started, "P112 statement Q2$c"));
        assert!(!f(Prop::Founded, "https://en.wikipedia.org/wiki/Zorbia") && !f(Prop::Died, "https://en.wikipedia.org/wiki/Bo_Dax") && !f(Prop::Capital, "P36 statement Q1$d"));
        // Kept for checks, never told.
        let i = Item { facts: vec![Fact::new(Prop::Died, "in 2001", "P570 statement Q1$b")], ..Item::default() };
        assert!(i.of(Prop::Died).is_empty() && i.known(Prop::Died).len() == 1);
        assert_eq!(Item::parse(&i.row()).unwrap().known(Prop::Died).len(), 1);
        let labelled = Item { facts: vec![Fact { label: "Incorporated".into(), ..Fact::new(Prop::Founded, "in 1851 (city)", "https://en.wikipedia.org/wiki/Daxton") }], ..Item::default() };
        assert_eq!(Item::parse(&labelled.row()).unwrap(), labelled);
    }

    #[test]
    fn says_the_where_english_does() {
        for (n, want) in [("United States", "the United States"), ("Czech Republic", "the Czech Republic"), ("Republic of Ireland", "the Republic of Ireland"), ("France", "France"), ("The Gambia", "The Gambia"), ("Isle of Man", "the Isle of Man"), ("Maurya empire", "the Maurya empire"), ("Federation of Malaya", "the Federation of Malaya"), ("British Raj", "the British Raj"), ("French Mandate for Syria", "the French Mandate for Syria"), ("City of Dax", "City of Dax"), ("Union", "Union"), ("Order of the Dax", "the Order of the Dax")] {
            assert_eq!(with_the(n), want);
        }
    }
}
