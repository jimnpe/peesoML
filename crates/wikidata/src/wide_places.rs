//! Where something is, as exactly as Wikidata says: an organisation's headquarters, a team's home
//! venue, the building a painting hangs in, each with its town and region. A birthplace that is a
//! farm or a building gets its town too: hardly anyone knows where Sinking Spring Farm is.

use std::collections::{BTreeMap, HashMap, HashSet};
use fs_err as fs;
use std::io;
use std::path::Path;

use almanac::{Fact, Prop, Sort, key};

use crate::sparql::rows;
use crate::wide::AROUND_DIR;
use crate::wide_build::{Facts, is_area};
use crate::wide_compile::{HUMAN, Known, source};
use crate::wide_founders::PLACES;
use crate::wide_read::{Raw, number};

/// Something is "at" these, not "in" them.
const BUILDINGS: [&str; 55] = [
    "farm", "farmhouse", "farmstead", "building", "skyscraper", "house", "palace", "castle", "château", "hospital", "clinic", "hotel", "estate", "plantation", "manor", "mansion", "ranch", "homestead", "villa", "monument", "memorial", "museum", "cabin",
    "residence", "cottage", "abbey", "monastery", "church", "cathedral", "fort", "fortress", "school", "university", "campus", "tower", "barracks", "camp", "station", "airport", "stadium", "arena", "venue", "theatre", "theater", "structure", "track", "circuit", "racecourse", "headquarters", "complex", "center", "gallery", "rink", "ballpark", "hall",
];

/// These have a seat too, but are where they are: a county isn't "based in" its main town.
const TERRITORIES: [&str; 19] = ["county", "district", "region", "municipality", "ward", "state", "province", "city", "town", "commune", "village", "park", "reserve", "forest", "area", "territory", "oblast", "privileges", "site"];

/// What the answers say around a place too small for the slices.
#[derive(Default)]
struct Small {
    kinds: HashSet<String>,
    /// ID and name of the areas it is in, and the names of theirs.
    areas: Vec<(String, String)>,
    wider: Vec<String>,
}

pub struct Places<'a> {
    items: &'a BTreeMap<u64, Raw>,
    known: &'a Known,
    small: HashMap<String, Small>,
}

fn add<T: PartialEq>(list: &mut Vec<T>, x: T) {
    if !list.contains(&x) {
        list.push(x);
    }
}

impl<'a> Places<'a> {
    pub fn new(cache: &Path, items: &'a BTreeMap<u64, Raw>, known: &'a Known, missing: &mut Vec<String>) -> io::Result<Self> {
        let mut small: HashMap<String, Small> = HashMap::new();
        if let Ok(files) = fs::read_dir(cache.join(AROUND_DIR)) {
            for file in files {
                for r in rows(&fs::read_to_string(file?.path())?) {
                    if let [item, kind, area, name, wider] = &r[..] {
                        let s = small.entry(item.clone()).or_default();
                        s.kinds.insert(kind.clone());
                        add(&mut s.areas, (area.clone(), name.clone()));
                        if !wider.is_empty() {
                            add(&mut s.wider, wider.clone());
                        }
                    }
                }
            }
        } else {
            missing.push(AROUND_DIR.to_string());
        }
        Ok(Self { items, known, small })
    }

    fn item(&self, id: &str) -> Option<&Raw> {
        self.items.get(&number(id)?)
    }

    fn is_building(&self, id: &str) -> bool {
        let known = self.item(id).map(|r| r.kinds.iter().filter_map(|k| self.known.names.get(k)).map(String::as_str).collect::<Vec<_>>());
        let kinds = known.or_else(|| Some(self.small.get(id)?.kinds.iter().map(String::as_str).collect())).unwrap_or_default();
        let any = |list: &[&str]| kinds.iter().any(|k| k.split([' ', '/', '-']).any(|w| list.contains(&w)));
        any(&BUILDINGS) && !any(&PLACES)
    }

    /// The areas around a place, the smallest first, then its countries.
    fn around(&self, id: &str, facts: &Facts) -> Vec<Fact> {
        let told = |id: &str| number(id).and_then(|n| facts.get(&n)).map(|l| l.iter().filter(|f| f.prop == Prop::In && !f.was).cloned().collect::<Vec<_>>());
        let itself = |id: &str, f: &Fact| self.known.same_place(self.item(id), &f.value);
        if let Some(list) = told(id) {
            return list.into_iter().filter(|f| !itself(id, f)).collect();
        }
        // In two counties at once: neither is told.
        let Some(Small { areas, wider, .. }) = self.small.get(id) else { return Vec::new() };
        let [(area, name)] = &areas[..] else { return Vec::new() };
        let mut out = vec![Fact::new(Prop::In, name, &format!("P131 of {id}"))];
        match told(area) {
            Some(list) => out.extend(list.into_iter().filter(|f| !itself(area, f))),
            None => out.extend(wider.first().filter(|w| wider.len() == 1 && key(w) != key(name)).map(|w| Fact::new(Prop::In, w, &format!("P131 of {area}")))),
        }
        out
    }

    /// "at Sinking Spring Farm, Hodgenville, Kentucky", when the place is a building or a farm.
    pub fn birthplace(&self, id: &str, name: &str, facts: &Facts) -> Option<String> {
        if !self.is_building(id) {
            return None;
        }
        let areas: Vec<String> = self.around(id, facts).into_iter().filter(is_area).map(|f| f.value).collect();
        // The town and the region: the county between them says little.
        let ends = match &areas[..] {
            [first, .., last] => vec![first, last],
            one => one.iter().collect(),
        };
        Some(format!("at {}", std::iter::once(&name.to_string()).chain(ends).cloned().collect::<Vec<_>>().join(", ")))
    }

    /// The one place the item is at now by this property.
    fn seat(&self, raw: &Raw, prop: &str) -> Option<Fact> {
        let ended = |st: &str| raw.until.get(st).is_some_and(|w| self.known.past(*w));
        let now: Vec<_> = raw.of(prop, &self.known.names).into_iter().filter(|v| !ended(v.2) && !self.known.ended.contains(v.0)).collect();
        let [(id, name, st)] = now[..] else { return None };
        if self.known.countries.contains(id) {
            return None;
        }
        let at = if self.is_building(id) { "at " } else { "" };
        Some(Fact::new(Prop::In, &format!("{at}{name}"), &source(prop, &[st])))
    }

    /// Tells each organisation, team and work by its seat, venue or building, where it has one.
    pub fn add_seats(&self, facts: &mut Facts) {
        let mut changed = Vec::new();
        for (id, raw) in self.items {
            let kinds = || raw.kinds.iter().filter_map(|k| self.known.names.get(k));
            let Some(old) = facts.get(id).filter(|_| !raw.is_country() && !raw.kinds.iter().any(|k| k == HUMAN)) else { continue };
            let old: Vec<&Fact> = old.iter().filter(|f| f.prop == Prop::In).collect();
            // A painting hangs somewhere; for a text or a treaty the place can be where it was signed.
            let art = matches!(self.known.sort(*id, raw), Sort::Painted | Sort::Made);
            // Without a country it isn't anywhere: a language, a story.
            if old.is_empty() && !art || kinds().any(|k| k.contains("fictional") || k.starts_with("department of ") || TERRITORIES.contains(&k.split(" of ").next().unwrap_or(k).split(" in ").next().unwrap_or(k).rsplit(' ').next().unwrap_or(k))) {
                continue;
            }
            let team = kinds().any(|k| k.ends_with("team") || k.ends_with("club"));
            let props: &[&str] = if art { &["P276"] } else if team { &["P115", "P159"] } else { &["P159"] };
            let Some(seat) = props.iter().find_map(|p| self.seat(raw, p)) else { continue };
            let Some(place) = raw.values.iter().find(|v| seat.source.ends_with(&v.2)).map(|v| &v.1) else { continue };
            if *place == format!("Q{id}") {
                continue;
            }
            let was = old.iter().any(|f| f.was);
            let mut list = vec![Fact { was, ..seat }];
            list.extend(self.around(place, facts).into_iter().map(|f| Fact { was, ..f }));
            if list.iter().skip(1).all(is_area) {
                list.extend(old.iter().filter(|f| !is_area(f)).map(|f| (*f).clone()));
            }
            let mut seen = HashSet::new();
            list.retain(|f| seen.insert(key(f.value.trim_start_matches("at "))));
            changed.push((*id, list));
        }
        for (id, list) in changed {
            let own = facts.entry(id).or_default();
            own.retain(|f| f.prop != Prop::In);
            own.extend(list);
        }
    }
}
