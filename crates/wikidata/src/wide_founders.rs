//! Who founded something, from all its founder statements: founding members aren't founders, and
//! a founder that better sourced statements or the dates speak against is held back.

use std::collections::BTreeMap;

use almanac::when::Exact;

use crate::wide_compile::Known;
use crate::wide_read::{Raw, number};

/// Kinds of settlements. A town has one founder or a few who are known together, so a founder
/// without a source beside one with a source is a rival claim. A company's founders are often
/// sourced unevenly, and all right.
pub(crate) const PLACES: [&str; 11] = ["city", "town", "village", "settlement", "municipality", "commune", "locality", "borough", "metropolis", "capital", "polis"];

/// Made by a law or a government, so whoever drafted or signed it didn't found it.
pub(crate) fn by_law(kind: &str) -> bool {
    const IN: [&str; 14] = ["government agency", "government department", "caretaker government", "federal agency", "federal executive", "federal government", "executive department", "central bank", "intelligence agency", "space agency", "law enforcement", "legislat", "parliament", "statutory"];
    const LAST: [&str; 12] = ["agreement", "convention", "army", "navy", "forces", "ministry", "law", "act", "statute", "court", "constitution", "treaty"];
    // "Intergovernmental organization", "non-governmental organization".
    !kind.contains("governmental") && (IN.iter().any(|w| kind.contains(w)) || LAST.contains(&kind.split(" of ").next().unwrap_or(kind).rsplit(' ').next().unwrap_or(kind)))
}

/// Item ID, name, statement ID.
pub type Value = (String, String, String);

#[derive(Debug, Default)]
pub struct Founders {
    pub told: Vec<Value>,
    /// Name, statement ID, why not.
    pub held: Vec<(String, String, &'static str)>,
}

pub fn founders(raw: &Raw, items: &BTreeMap<u64, Raw>, known: &Known) -> Founders {
    let mut out = Founders::default();
    let all: Vec<Value> = raw.of("P112", &known.names).into_iter().map(|v| (v.0.into(), v.1.into(), v.2.into())).collect();
    let states = all.iter().filter(|v| known.countries.contains(&v.0)).count();
    let sourced = |v: &Value| raw.founders.get(&v.2).is_some_and(|f| f.1 > 0);
    let place = raw.kinds.iter().filter_map(|k| known.names.get(k)).any(|k| k.split([' ', '/']).any(|w| PLACES.contains(&w)));
    let rivals = place && all.iter().any(sourced);
    // A religion can have legendary founders listed too: with no source at all, a founder with a
    // page in many languages beats one without.
    let known_one = |v: &Value| number(&v.0).is_some_and(|n| items.contains_key(&n));
    let religion = raw.kinds.iter().filter_map(|k| known.names.get(k)).any(|k| k.ends_with("religion"));
    let unknown = religion && !all.iter().any(sourced) && all.iter().any(known_one);
    // A founder has to be alive when it was founded, give or take a year of counting.
    let years: Vec<i64> = raw.dates.iter().filter(|d| d.0 == "P571" && d.1.exact >= Exact::Year).map(|d| d.1.year).collect();
    let span = years.iter().min().zip(years.iter().max());
    let alive = |v: &Value| {
        let Some(((first, last), who)) = span.zip(number(&v.0).and_then(|n| items.get(&n))) else { return true };
        let year = |prop: &str| who.dates.iter().filter(|d| d.0 == prop && d.1.exact >= Exact::Year).map(|d| d.1.year).collect::<Vec<_>>();
        year("P569").iter().min().is_none_or(|b| b <= last) && year("P570").iter().max().is_none_or(|d| d + 1 >= *first)
    };
    let law = !place && raw.kinds.iter().filter_map(|k| known.names.get(k)).any(|k| by_law(k));
    let values: std::collections::HashSet<&String> = raw.values.iter().filter(|v| v.0 == "P112").map(|v| &v.1).collect();
    let nameless = raw.hidden || values.len() > all.len();
    for v in all {
        let founder = raw.founders.get(&v.2).is_some_and(|f| f.0.contains("founder"));
        let member = raw.founders.get(&v.2).is_some_and(|f| f.0.split(' ').any(|w| w == "member"));
        let why = if law && !founder {
            "made by a law or a government"
        } else if member || states > 1 && known.countries.contains(&v.0) {
            "a founding member"
        } else if rivals && !sourced(&v) {
            "no source, and another founder has one"
        } else if unknown && !known_one(&v) {
            "no source, and little known beside another founder"
        } else if !alive(&v) {
            "not alive when it was founded"
        } else {
            out.told.push(v);
            continue;
        };
        out.held.push((v.1, v.2, why));
    }
    // "Co-founded" names everyone, or nobody is named.
    if nameless && out.told.len() > 1 {
        out.held.extend(out.told.drain(..).map(|v| (v.1, v.2, "not every founder has a name here")));
    }
    out
}
