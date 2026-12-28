//! The dates, places and makers read online (see `dated` and `wikidata`), kept as an almanac
//! next to the overlay: `online.hdc` → `online.hdc.almanac`. One item per thing looked up, each
//! fact with the page it was read on; a new look-up replaces what an older one kept for the same
//! item. Like the overlay it is only a bonus, and deleting the file takes it all back.

use fs_err as fs;
use std::io;
use std::path::{Path, PathBuf};

use almanac::when::When;
use almanac::{Fact, Item, Prop, Sort, to_text};

use crate::dated::date_at;

/// The file's credit line: every fact names its own page.
pub const CREDIT: &str = "read online, not yet confirmed";

pub fn path(overlay: &Path) -> PathBuf {
    PathBuf::from(format!("{}.almanac", overlay.display()))
}

/// A person may be this old and alive.
const LONGEST_LIFE: i64 = 115;
const ADULT: i64 = 18;
/// Days a death waits before it is told.
const DEATH_WAITS: i64 = 42;

/// The year and last day a value such as "on 1 July 2003" or "in 2003" can mean.
fn when(value: &str) -> Option<When> {
    let t: Vec<String> = value.split_whitespace().skip(1).map(str::to_string).collect();
    date_at(&t, 0).map(|d| d.0)
}

/// The rules of the built-in almanac for people (DECISIONS 2026-12-23, 2026-12-24), on what was
/// read online too: of the living only the year of birth and no birthplace, nothing on anyone
/// under 18, and a death only once it is six weeks old. `today`: `YYYY-MM-DD`.
pub fn for_people(facts: &mut Vec<(Prop, String, String)>, today: &str) {
    let Some(now) = When::read(today, 11, false) else { return facts.clear() };
    let of = |p: Prop, f: &[(Prop, String, String)]| f.iter().find(|x| x.0 == p).and_then(|x| when(&x.1));
    if of(Prop::Died, facts).is_some_and(|d| d.last_day() > now.last_day() - DEATH_WAITS) {
        facts.retain(|x| x.0 != Prop::Died);
    }
    let born = of(Prop::Born, facts);
    let living = !facts.iter().any(|x| x.0 == Prop::Died) && born.is_none_or(|b| now.year - b.year < LONGEST_LIFE) && (born.is_some() || facts.iter().any(|x| x.0 == Prop::BornIn));
    if !living {
        return;
    }
    if born.is_none_or(|b| now.year - b.year <= ADULT) {
        return facts.retain(|x| !matches!(x.0, Prop::Born | Prop::BornIn | Prop::Died));
    }
    facts.retain(|x| x.0 != Prop::BornIn);
    for f in facts.iter_mut().filter(|x| x.0 == Prop::Born) {
        f.1 = born.map_or(f.1.clone(), |b| b.year_only().say());
    }
}

/// An item for the almanac: `id` names where it was read, `facts` are (what, value, the page's
/// address), told only as the rules for people allow.
pub fn item(id: &str, links: u32, name: &str, kind: &str, facts: &[(Prop, String, String)], today: &str) -> Item {
    let mut allowed = facts.to_vec();
    for_people(&mut allowed, today);
    let mut facts: Vec<Fact> = allowed.iter().map(|(p, v, url)| Fact::new(*p, v, url)).collect();
    let founders: Vec<String> = facts.iter().filter(|f| f.prop == Prop::Founder).map(|f| f.value.clone()).collect();
    for f in facts.iter_mut().filter(|f| f.prop == Prop::Founder) {
        f.with = founders.iter().filter(|o| **o != f.value).cloned().collect();
    }
    Item { id: id.to_string(), links, name: name.to_string(), kind: kind.to_string(), sort: Sort::of(kind.split(", ")), facts }
}

/// The item for what one page gave (`dated`), each fact with the page's address; a date from
/// the page's box keeps the box's label ("Incorporated").
pub fn from_page(url: &str, name: &str, dated: &[crate::dated::Dated], today: &str) -> Item {
    let facts: Vec<_> = dated.iter().map(|d| (d.prop, d.value.clone(), url.to_string())).collect();
    let mut out = item(url, 0, name, "", &facts, today);
    for f in &mut out.facts {
        f.label = dated.iter().find(|d| d.prop == f.prop && d.value == f.value).and_then(|d| d.label.clone()).unwrap_or_default();
    }
    out
}

/// Keeps `item` (under its own name and the `asked` ones), in place of what an earlier look-up
/// kept for it.
pub fn keep(overlay: &Path, item: &Item, asked: &[String]) -> io::Result<()> {
    // A backup's pause holds it off, before anything is read or changed.
    let _leave = maintenance::writing()?;
    let file = path(overlay);
    let old = fs::read_to_string(&file).unwrap_or_default();
    let other = |l: &&str| {
        let c: Vec<&str> = l.split('\t').collect();
        !l.starts_with('#') && !l.is_empty() && c.get(2) != Some(&item.id.as_str())
    };
    let mut rows: Vec<String> = old.lines().filter(other).map(str::to_string).collect();
    rows.push(item.row());
    for a in asked.iter().filter(|a| almanac::key(a) != almanac::key(&item.name)) {
        rows.push(item.alias_row(a));
    }
    let tmp = file.with_extension("almanac.new");
    fs::write(&tmp, to_text(CREDIT, &[], rows))?;
    fs::rename(&tmp, &file)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_one_item_per_lookup() {
        let overlay = std::env::temp_dir().join(format!("peeso_notes_{}.hdc", std::process::id()));
        let url = "https://en.wikipedia.org/wiki/Zorbia_Wug".to_string();
        let first = item(&url, 0, "Zorbia Wug", "", &[(Prop::Born, "in 1990".into(), url.clone())], "2026-12-25");
        keep(&overlay, &first, &["zorbia wug".into()]).unwrap();
        let again = item(&url, 0, "Zorbia Wug", "", &[(Prop::Born, "on 2 May 1890".into(), url.clone()), (Prop::BornIn, "Dax".into(), url.clone()), (Prop::Died, "in 1950".into(), url.clone())], "2026-12-25");
        keep(&overlay, &again, &["the wug".into()]).unwrap();
        let a = almanac::Almanac::open(&path(&overlay)).unwrap();
        let found = a.find("zorbia wug");
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].1.of(Prop::Born)[0].value, "on 2 May 1890");
        assert_eq!(a.find("the wug")[0].1.id, url);
        assert_eq!(a.credit, CREDIT);
        fs::remove_file(path(&overlay)).unwrap();
    }

    #[test]
    fn people_rules() {
        let f = |born: &str, died: Option<&str>| {
            let mut v = vec![(Prop::Born, born.to_string(), String::new()), (Prop::BornIn, "Dax".to_string(), String::new())];
            v.extend(died.map(|d| (Prop::Died, d.to_string(), String::new())));
            for_people(&mut v, "2026-12-25");
            v.into_iter().map(|x| (x.0, x.1)).collect::<Vec<_>>()
        };
        assert_eq!(f("on 1 July 2003", None), [(Prop::Born, "in 2003".to_string())]);
        assert!(f("on 1 July 2010", None).is_empty());
        assert_eq!(f("on 1 July 1900", Some("on 1 December 2026")), [(Prop::Born, "on 1 July 1900".to_string()), (Prop::BornIn, "Dax".to_string())]);
        assert_eq!(f("on 1 July 1900", Some("on 1 May 1980")).len(), 3);
    }
}
