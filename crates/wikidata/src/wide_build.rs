//! Builds the `wide` import's almanac file from the cache: the facts of every item, told from
//! both sides, with its other names.

use std::collections::{BTreeMap, HashMap, HashSet};
use fs_err as fs;
use std::io;
use std::path::{Path, PathBuf};

use almanac::{Fact, Item, Never, Prop, Sort, key, to_text};

use crate::compile::fetched_dates;
use crate::wide::MIN_LINKS;
use crate::wide_compile::{HUMAN, Known, MOST, MOST_AREAS, Stats, drop_odd_countries, is_a_name, is_unclear, source};
use crate::wide_founders::{by_law, founders};
use crate::wide_places::Places;
use crate::wide_read::{Raw, number, read};

pub(crate) type Facts = HashMap<u64, Vec<Fact>>;

/// Where the founders held back are listed for a person to look at.
pub fn held_path(out: &Path) -> PathBuf {
    PathBuf::from(format!("{}.held.tsv", out.display()))
}

/// Builds the almanac at `out` from the cache, without anything on the `never` list.
pub fn compile(cache: &Path, out: &Path, never: &Never) -> io::Result<Stats> {
    let mut st = Stats { fetched: fetched_dates(cache), ..Stats::default() };
    let mut items = read(cache, &mut st.missing)?;
    st.odd_countries = drop_odd_countries(&mut items);
    items.retain(|id, raw| !never.has(&format!("Q{id}")) && !raw.name().is_some_and(|n| never.has(n)));
    for raw in items.values_mut() {
        raw.hidden = raw.values.iter().any(|v| v.0 == "P112" && never.has(&v.1));
        raw.values.retain(|v| !never.has(&v.0) && !never.has(&v.1));
        raw.dates.retain(|d| !never.has(&d.0));
    }
    let known = Known::new(cache, &items, never, &mut st)?;
    let mut facts: Facts = items.iter().map(|(&id, raw)| (id, raw.facts(id, &known, &mut st))).collect();
    wider_areas(&items, &known, &mut facts);
    let places = Places::new(cache, &items, &known, &mut st.missing)?;
    places.add_seats(&mut facts);
    add_makers(&items, &known, &mut facts, &mut st);
    add_other_side(&items, &known, &places, &mut facts);
    let lines = lines(&items, &known, facts, &mut st);

    let credit = format!("Wikidata (CC0 1.0), fetched {}", st.fetched.1);
    let notes = [format!("Items with at least {MIN_LINKS} language links. Living people: year of birth only.")];
    let part = out.with_extension("part");
    fs::write(&part, to_text(&credit, &notes, lines))?;
    fs::rename(&part, out)?;
    let held: String = st.held.iter().map(|h| h.join("\t") + "\n").collect();
    fs::write(held_path(out), format!("item\tfounder\tstatement\twhy it is held back\n{held}"))?;
    Ok(st)
}

/// The ID of the area something is in.
fn area_of(raw: &Raw, known: &Known) -> Option<String> {
    raw.of("P131", &known.names).first().map(|v| v.0.to_string())
}

pub(crate) fn is_area(f: &Fact) -> bool {
    f.prop == Prop::In && f.source.starts_with("P131")
}

fn areas(facts: &Facts) -> HashMap<String, Fact> {
    facts.iter().filter_map(|(id, f)| Some((format!("Q{id}"), f.iter().find(|f| is_area(f))?.clone()))).collect()
}

/// A town in two counties of one state is told by the state. Some counties are too little known
/// to be here; the others speak for them.
fn shared_areas(items: &BTreeMap<u64, Raw>, known: &Known, facts: &mut Facts) {
    let areas = areas(facts);
    for (id, raw) in items {
        let list = facts.entry(*id).or_default();
        let around: Vec<&Fact> = raw.of("P131", &known.names).iter().filter_map(|v| areas.get(v.0)).collect();
        // Two provinces of one country: the country is told already.
        if !list.iter().any(is_area)
            && let [first, rest @ ..] = &around[..]
            && !rest.is_empty()
            && rest.iter().all(|a| a.value == first.value)
            && !list.iter().any(|f| f.prop == Prop::In && f.value == first.value)
        {
            let at = list.iter().position(|f| f.prop == Prop::In).unwrap_or(list.len());
            let was = list.get(at).is_some_and(|f| f.was);
            list.insert(at, Fact { was, ..(*first).clone() });
        }
    }
}

/// A town's county is in a state: each area's own area is told too, up to the country.
fn wider_areas(items: &BTreeMap<u64, Raw>, known: &Known, facts: &mut Facts) {
    shared_areas(items, known, facts);
    let areas = areas(facts);
    for (id, raw) in items {
        let list = facts.entry(*id).or_default();
        let Some(at) = list.iter().position(is_area) else { continue };
        let was = list[at].was;
        let mut area = area_of(raw, known);
        for n in 1..=MOST_AREAS {
            let Some(wider) = area.as_ref().and_then(|a| areas.get(a)) else { break };
            if list.iter().any(|f| f.prop == Prop::In && f.value == wider.value) {
                break;
            }
            if known.same_place(area.as_deref().and_then(number).and_then(|n| items.get(&n)), &wider.value) {
                break;
            }
            list.insert(at + n, Fact { was, ..wider.clone() });
            area = items.get(&number(area.as_deref().unwrap_or_default()).unwrap_or(0)).and_then(|r| area_of(r, known));
        }
    }
}

/// Founders, and who made what isn't written: software, a map.
fn add_makers(items: &BTreeMap<u64, Raw>, known: &Known, facts: &mut Facts, st: &mut Stats) {
    for (id, raw) in items {
        let Some(name) = raw.name() else { continue };
        let list = facts.entry(*id).or_default();
        // Nobody founded a person, whatever a statement put the wrong way round says.
        if raw.kinds.iter().any(|k| k == HUMAN) || Sort::happens(raw.kinds.iter().filter_map(|k| known.names.get(k)).map(String::as_str)) {
            continue;
        }
        let who = founders(raw, items, known);
        st.held.extend(who.held.into_iter().map(|(founder, statement, why)| [format!("Q{id} {name}"), founder, statement, why.to_string()]));
        list.extend(who.told.iter().map(|v| Fact::new(Prop::Founder, &v.1, &source("P112", &[&v.2]))));
        let law = raw.kinds.iter().filter_map(|k| known.names.get(k)).any(|k| by_law(k));
        if who.told.is_empty() && !law && !known.sort(*id, raw).is_written() {
            let authors: Vec<Fact> = list.iter().filter(|f| f.prop == Prop::Author).cloned().collect();
            list.extend(authors.into_iter().map(|f| Fact { prop: Prop::Founder, ..f }));
        }
    }
}

/// Places by name, to tell namesakes apart: "Medford, Massachusetts".
struct Namesakes<'a> {
    places: HashMap<String, Vec<(u32, u64)>>,
    facts: &'a Facts,
}

impl<'a> Namesakes<'a> {
    fn new(items: &BTreeMap<u64, Raw>, facts: &'a Facts) -> Self {
        let mut places: HashMap<String, Vec<(u32, u64)>> = HashMap::new();
        for (id, raw) in items {
            if let Some(name) = raw.name()
                && facts[id].iter().any(|f| f.prop == Prop::In)
            {
                places.entry(key(name)).or_default().push((raw.links, *id));
            }
        }
        Self { places, facts }
    }

    /// The name, with the area it is in unless it is by far the best known place of that name.
    fn apart(&self, id: u64, name: &str) -> String {
        let same = self.places.get(&key(name)).map_or(&[][..], Vec::as_slice);
        let Some(own) = same.iter().find(|p| p.1 == id) else { return name.into() };
        if same.iter().all(|p| p.1 == id || p.0 * 2 < own.0) {
            return name.into();
        }
        let area = self.facts[&id].iter().rfind(|f| is_area(f)).or_else(|| self.facts[&id].iter().find(|f| f.prop == Prop::In));
        area.filter(|a| key(&a.value) != key(name)).map_or(name.into(), |a| format!("{name}, {}", a.value))
    }
}

/// The same facts told of the other side: what someone wrote or founded, what is ruled from here.
fn add_other_side(items: &BTreeMap<u64, Raw>, known: &Known, seats: &Places, facts: &mut Facts) {
    let mut other: Vec<(u32, u64, Fact)> = Vec::new();
    let namesakes = Namesakes::new(items, facts);
    let mut born: Vec<(u64, String)> = Vec::new();
    for (id, raw) in items {
        let Some(name) = raw.name() else { continue };
        let sort = known.sort(*id, raw);
        for f in &facts[id] {
            let (prop, back) = match f.prop {
                Prop::Author if sort.is_written() => ("P50", Prop::Wrote),
                Prop::Founder => (if f.source.starts_with("P50") { "P50" } else { "P112" }, Prop::Started),
                Prop::Capital => ("P36", Prop::CapitalOf),
                Prop::BornIn => {
                    let place = raw.of("P19", &known.names).into_iter().find(|v| v.1 == f.value).map(|v| v.0);
                    born.extend(place.and_then(|p| Some((*id, seats.birthplace(p, &f.value, facts).or_else(|| Some(namesakes.apart(number(p)?, &f.value)))?))));
                    continue;
                }
                _ => continue,
            };
            let Some(v) = raw.of(prop, &known.names).into_iter().find(|v| f.source.ends_with(v.2)) else { continue };
            let Some(who) = number(v.0).filter(|q| facts.contains_key(q)) else { continue };
            let value = if back == Prop::CapitalOf { namesakes.apart(*id, name) } else { name.clone() };
            let sort = if back == Prop::Started || sort == Sort::Attributed { sort } else { Sort::default() };
            let others = facts[id].iter().filter(|o| back == Prop::Started && o.prop == Prop::Founder && o.value != f.value);
            let with = others.map(|o| o.value.clone()).collect();
            other.push((raw.links, who, Fact { prop: back, value, sort, with, ..f.clone() }));
        }
    }
    for (id, place) in born {
        if let Some(f) = facts.get_mut(&id).and_then(|l| l.iter_mut().find(|f| f.prop == Prop::BornIn)) {
            f.value = place;
        }
    }
    other.sort_by(|a, b| a.2.was.cmp(&b.2.was).then(b.0.cmp(&a.0)).then_with(|| a.2.value.cmp(&b.2.value)));
    for (_, who, fact) in other {
        let list = facts.entry(who).or_default();
        if list.iter().filter(|f| f.prop == fact.prop).count() < MOST {
            list.push(fact);
        }
    }
}

fn lines(items: &BTreeMap<u64, Raw>, known: &Known, mut facts: Facts, st: &mut Stats) -> Vec<String> {
    // Something well known without a fact is kept when it shares a name with something that has
    // one, so that the lesser known isn't taken for it ("Red Sea" is a state of Sudan too).
    let told: HashSet<String> = items.iter().filter(|(id, _)| facts.get(id).is_some_and(|f| !f.is_empty())).flat_map(|(_, raw)| raw.all_names()).map(|n| key(n)).collect();
    let unclear: HashSet<String> = items.values().filter_map(|raw| Some((raw, raw.name()?))).flat_map(|(raw, name)| raw.aliases.iter().filter(|a| is_unclear(a, name))).map(|a| key(a)).collect();
    let mut lines = Vec::new();
    for (id, raw) in items {
        let (Some(name), Some(facts)) = (raw.name(), facts.remove(id)) else { continue };
        // "The pyramids" are asked for like a club called Pyramids.
        let shares = |n: &String| told.contains(&key(n)) || told.contains(&format!("{}s", key(n)));
        if facts.is_empty() && !raw.all_names().any(shares) {
            continue;
        }
        for f in &facts {
            *st.per_property.entry(f.prop.name()).or_default() += 1;
        }
        let country = raw.is_country().then(|| "country".to_string());
        let kind = country.or_else(|| raw.kinds.iter().find_map(|k| known.names.get(k).cloned())).unwrap_or_default();
        let item = Item { id: format!("Q{id}"), links: raw.links, name: name.clone(), kind, sort: known.sort(*id, raw), facts };
        lines.push(item.row());
        st.items += 1;
        let mut keys = HashSet::from([key(name), String::new()]);
        for alias in raw.all_names() {
            if keys.insert(key(alias)) && !unclear.contains(&key(alias)) && (!raw.kinds.iter().any(|k| k == HUMAN) || is_a_name(alias, name)) {
                lines.push(item.alias_row(alias));
                st.names += 1;
            }
        }
    }
    lines
}
