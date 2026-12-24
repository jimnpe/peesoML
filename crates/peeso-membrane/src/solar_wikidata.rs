//! The Wikidata part: cached query answers → graph. No network.

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::io;
use std::path::Path;

use wikidata::sparql::{LABELS_DIR, rows};

use crate::fetch::{LINKS_DIR, NUMBERS_DIR, TEXTS_DIR};
use crate::image::{Graph, Number};
use crate::props::{Kind, kind, unit};

const ENTITY: &str = "http://www.wikidata.org/entity/";

#[derive(Debug, Default)]
pub struct Stats {
    pub items: usize,
    pub items_without_label: usize,
    pub unknown_values: usize,
    /// Numbers dropped, per measure and unit.
    pub units_dropped: BTreeMap<String, usize>,
}

pub(crate) fn read_rows(cache: &Path, dir: &str) -> io::Result<Vec<Vec<String>>> {
    let mut files: Vec<_> = fs::read_dir(cache.join(dir))?.filter_map(Result::ok).map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "tsv")).collect();
    files.sort();
    let mut out = Vec::new();
    for f in files {
        out.extend(rows(&fs::read_to_string(f)?));
    }
    Ok(out)
}

/// `<http://www.wikidata.org/entity/Q111> Point(lon lat)`: longitude and latitude, if the globe
/// is named (without one the point is on Earth).
fn point(text: &str) -> Option<(f64, f64)> {
    let rest = text.strip_prefix('<')?.split_once("Point(")?.1.strip_suffix(')')?;
    let (lon, lat) = rest.split_once(' ')?;
    Some((lon.parse().ok()?, lat.parse().ok()?))
}

/// The label of each item: English first, else `mul`.
fn best_label<'a>(slot: &mut HashMap<&'a str, (&'a str, bool)>, item: &'a str, text: &'a str, lang: &str) {
    let e = slot.entry(item).or_insert((text, lang == "en"));
    if lang == "en" && !e.1 {
        *e = (text, true);
    }
}

pub fn build(cache: &Path) -> io::Result<(Graph, Stats)> {
    let (mut g, mut st) = (Graph::default(), Stats::default());
    let uri = |q: &str| format!("{ENTITY}{q}");
    let (names, links) = (read_rows(cache, LABELS_DIR)?, read_rows(cache, LINKS_DIR)?);
    let mut label = HashMap::new();
    for r in names.iter().filter(|r| r.len() == 4 && r[1] == "label") {
        best_label(&mut label, &r[0], &r[2], &r[3]);
    }
    let items = fs::read_to_string(cache.join("items.txt"))?;
    for q in items.lines() {
        match label.get(q) {
            Some((l, _)) => {
                g.node(&uri(q), l);
                st.items += 1;
            }
            None => st.items_without_label += 1,
        }
    }
    for r in links.iter().filter(|r| r.len() == 6) {
        best_label(&mut label, &r[3], &r[4], &r[5]);
    }
    for r in links.iter().filter(|r| r.len() == 6) {
        let (Some(item), Some(Kind::Link(exact, rel, forward))) = (g.find(&uri(&r[0])), kind(&r[1])) else { continue };
        // "Unknown value" comes back as a blank or generated node, never as an item.
        if !wikidata::sparql::is_qid(&r[3]) {
            st.unknown_values += 1;
            continue;
        }
        let value = g.node(&uri(&r[3]), label[r[3].as_str()].0);
        let credit = format!("{} {} statement {}", r[0], r[1], r[2]);
        let (from, to) = if forward { (item, value) } else { (value, item) };
        g.edge(from, to, exact, rel, credit);
    }
    for r in names.iter().filter(|r| r.len() == 4 && r[1] == "alias") {
        if let Some(item) = g.find(&uri(&r[0])) {
            g.alias(item, &r[2], format!("{} alias \"{}\"", r[0], r[2]));
        }
    }
    for r in read_rows(cache, NUMBERS_DIR)?.iter().filter(|r| r.len() == 5) {
        let (Some(node), Some(Kind::Number(measure)), Ok(amount)) = (g.find(&uri(&r[0])), kind(&r[1]), r[3].parse::<f64>()) else { continue };
        let Some((name, factor)) = unit(measure, &r[4]) else {
            *st.units_dropped.entry(format!("{measure} in {}", r[4])).or_default() += 1;
            continue;
        };
        g.numbers.push(Number { node, measure: measure.into(), value: amount * factor, unit: name.into(), credit: format!("{} {} statement {}", r[0], r[1], r[2]) });
    }
    for r in read_rows(cache, TEXTS_DIR)?.iter().filter(|r| r.len() == 4) {
        let Some(node) = g.find(&uri(&r[0])) else { continue };
        let credit = format!("{} {} statement {}", r[0], r[1], r[2]);
        match kind(&r[1]) {
            Some(Kind::Key(catalogue)) => g.key.push((node, catalogue, r[3].clone())),
            Some(Kind::Alias) => g.alias(node, &r[3], credit),
            Some(Kind::Point) => {
                let Some((lon, lat)) = point(&r[3]) else { continue };
                for (measure, value) in [("longitude", lon.rem_euclid(360.0)), ("latitude", lat)] {
                    g.numbers.push(Number { node, measure: measure.into(), value, unit: "deg".into(), credit: credit.clone() });
                }
            }
            _ => {}
        }
    }
    Ok((g, st))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_points_on_other_bodies_only() {
        assert_eq!(point("<http://www.wikidata.org/entity/Q111> Point(-4.5 13.25)"), Some((-4.5, 13.25)));
        assert_eq!(point("Point(2.0 48.0)"), None);
    }
}
