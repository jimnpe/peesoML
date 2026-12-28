//! Reads the cached answers of the `wide` import into one [`Raw`] per item, still in Wikidata's
//! terms; `wide_compile` puts them into words.

use std::collections::{BTreeMap, HashMap, HashSet};
use fs_err as fs;
use std::io;
use std::path::Path;

use almanac::when::When;

use crate::sparql::rows;
use crate::wide::{ENDS_DIR, MIN_LINKS, NAMES_DIR, path, slices};

const OLD_CALENDAR: &str = "Q1985786";

/// What the answers say of one item, before it is put into words.
#[derive(Default)]
pub struct Raw {
    pub links: u32,
    pub names: BTreeMap<String, String>,
    pub aliases: Vec<String>,
    pub kinds: Vec<String>,
    /// Property, value, statement ID.
    pub values: Vec<(String, String, String)>,
    pub dates: Vec<(String, When, String)>,
    /// Founder statement ID: how the founder is meant ("founding member"), how many sources.
    pub founders: HashMap<String, (String, usize)>,
    /// A founder is on the "never say" list.
    pub hidden: bool,
    /// When it ended, and the statements about it that have ended.
    pub ended: Vec<When>,
    pub until: HashMap<String, When>,
    /// Count, when, statement ID.
    pub counts: Vec<(f64, String, String)>,
}

pub fn number(qid: &str) -> Option<u64> {
    qid.strip_prefix('Q')?.parse().ok()
}

fn read_time(time: &str, precision: &str, calendar: &str) -> Option<When> {
    When::read(time, precision.parse().unwrap_or(0), calendar == OLD_CALENDAR)
}

pub fn read(cache: &Path, missing: &mut Vec<String>) -> io::Result<BTreeMap<u64, Raw>> {
    let mut items: BTreeMap<u64, Raw> = BTreeMap::new();
    for slice in slices() {
        for (name, _) in crate::wide::queries(slice) {
            let rel = path(slice, name);
            let text = match fs::read_to_string(cache.join(&rel)) {
                Ok(text) => text,
                Err(e) if e.kind() == io::ErrorKind::NotFound => {
                    missing.push(rel);
                    continue;
                }
                Err(e) => return Err(e),
            };
            for r in rows(&text) {
                let Some(id) = r.first().and_then(|q| number(q)) else { continue };
                let raw = items.entry(id).or_default();
                match (name, &r[..]) {
                    ("labels", [_, links, text, lang]) => {
                        raw.links = links.parse().unwrap_or(MIN_LINKS);
                        raw.names.insert(lang.clone(), text.clone());
                    }
                    ("aliases", [_, _, text, _]) => raw.aliases.push(text.clone()),
                    ("dates" | "founding", [_, prop, st, time, precision, calendar]) if (prop == "P571") == (name == "founding") => {
                        raw.dates.extend(read_time(time, precision, calendar).map(|w| (prop.clone(), w, st.clone())));
                    }
                    ("ended", [_, _, _, time, precision, calendar]) => raw.ended.extend(read_time(time, precision, calendar)),
                    ("until" | "left", [_, st, time]) => {
                        // The service gives no precision here, so only the year counts.
                        if let Some(w) = When::read(time, 9, false) {
                            raw.until.insert(st.clone(), w);
                        }
                    }
                    ("founders", [_, st, role, sources]) => {
                        raw.founders.insert(st.clone(), (role.clone(), sources.parse().unwrap_or(0)));
                    }
                    ("counts", [_, st, n, time]) => raw.counts.extend(n.parse().ok().map(|n| (n, time.clone(), st.clone()))),
                    ("kinds", [_, _, _, value]) => raw.kinds.push(value.clone()),
                    (_, [_, prop, st, value]) => raw.values.push((prop.clone(), value.clone(), st.clone())),
                    _ => {}
                }
            }
        }
    }
    Ok(items)
}

/// When the values that no slice has have ended, by item ID.
pub fn value_ends(cache: &Path, missing: &mut Vec<String>) -> io::Result<Vec<(String, When)>> {
    let Ok(files) = fs::read_dir(cache.join(ENDS_DIR)) else {
        missing.push(ENDS_DIR.to_string());
        return Ok(Vec::new());
    };
    let mut out = Vec::new();
    for file in files {
        for r in rows(&fs::read_to_string(file?.path())?) {
            if let [id, _, _, time, precision, calendar] = &r[..] {
                out.extend(read_time(time, precision, calendar).map(|w| (id.clone(), w)));
            }
        }
    }
    Ok(out)
}

/// Item ID → its name: English, else the language-neutral one.
pub type Names = HashMap<String, String>;

pub fn names(cache: &Path, items: &BTreeMap<u64, Raw>, missing: &mut Vec<String>) -> io::Result<Names> {
    let mut out: Names = items.iter().filter_map(|(id, raw)| Some((format!("Q{id}"), raw.name()?.clone()))).collect();
    let Ok(files) = fs::read_dir(cache.join(NAMES_DIR)) else {
        missing.push(NAMES_DIR.to_string());
        return Ok(out);
    };
    for file in files {
        for r in rows(&fs::read_to_string(file?.path())?) {
            if let [id, name, lang] = &r[..]
                && (lang == "en" || !out.contains_key(id))
            {
                out.insert(id.clone(), name.clone());
            }
        }
    }
    Ok(out)
}

impl Raw {
    pub fn name(&self) -> Option<&String> {
        self.names.get("en").or_else(|| self.names.get("mul"))
    }

    pub fn all_names(&self) -> impl Iterator<Item = &String> {
        self.aliases.iter().chain(self.names.values())
    }

    /// The property's values that have a name: item ID, name, statement ID.
    pub fn of<'a>(&'a self, prop: &str, names: &'a Names) -> Vec<(&'a str, &'a str, &'a str)> {
        let mut seen = HashSet::new();
        self.values.iter().filter(|v| v.0 == prop && seen.insert(&v.1)).filter_map(|v| Some((v.1.as_str(), names.get(&v.1)?.as_str(), v.2.as_str()))).collect()
    }
}
