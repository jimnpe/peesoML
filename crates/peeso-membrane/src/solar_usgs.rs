//! The USGS part: the Gazetteer of Planetary Nomenclature's KML files (one per body) → graph.

use std::fs;
use std::io;
use std::path::Path;

use storage_mmap::Relation;

use crate::image::{Graph, Number};

#[derive(Debug, Default)]
pub struct Stats {
    pub bodies: usize,
    pub features: usize,
    /// Entries listed twice under one ID, with other figures: both figures are kept.
    pub listed_twice: usize,
    pub not_adopted: usize,
    pub unreadable: usize,
}

fn unescape(s: &str) -> String {
    s.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&#39;", "'").replace("&amp;", "&")
}

fn field(mark: &str, name: &str) -> Option<String> {
    let rest = mark.split_once(&format!("<SimpleData name=\"{name}\">"))?.1;
    let text = unescape(rest.split_once("</SimpleData>")?.0.trim());
    (!text.is_empty()).then_some(text)
}

/// "Crater, craters" → "crater".
fn kind_of(t: &str) -> String {
    t.split(',').next().unwrap_or(t).trim().to_lowercase()
}

/// `(file stem, body name)` pairs of `usgs-bodies.tsv`.
pub fn parse_bodies(text: &str) -> Vec<(String, String)> {
    text.lines().filter(|l| !l.starts_with('#')).filter_map(|l| l.split_once('\t')).map(|(a, b)| (a.trim().into(), b.trim().into())).collect()
}

/// Reads `<dir>/<STEM>_nomenclature_center_pts.kml` for every body. A missing file is an error:
/// a graph that silently lacks a body would look like a gap in the source.
pub fn build(dir: &Path, bodies: &[(String, String)]) -> io::Result<(Graph, Stats)> {
    let (mut g, mut st) = (Graph::default(), Stats::default());
    for (stem, body) in bodies {
        let path = dir.join(format!("{stem}_nomenclature_center_pts.kml"));
        let text = fs::read_to_string(&path).map_err(|e| io::Error::new(e.kind(), format!("{}: {e}", path.display())))?;
        let on = g.node(&format!("https://planetarynames.wr.usgs.gov/body/{stem}"), body);
        st.bodies += 1;
        for mark in text.split("<Placemark").skip(1) {
            let (Some(name), Some(kind), Some(link)) = (field(mark, "clean_name"), field(mark, "type"), field(mark, "link")) else {
                st.unreadable += 1;
                continue;
            };
            if field(mark, "approval").as_deref() != Some("Adopted by IAU") {
                st.not_adopted += 1;
                continue;
            }
            // The page's address is the entry's own ID here; the same ID on Wikidata is the
            // answer key, so the matcher gets neither.
            let again = g.find(&link).is_some();
            let node = g.node(&link, &name);
            let kind = kind_of(&kind);
            let class = g.node(&format!("https://planetarynames.wr.usgs.gov/type/{kind}"), &kind);
            g.edge(node, on, "OnBody", Relation::AtLocation, link.clone());
            g.edge(node, class, "IsA", Relation::IsA, link.clone());
            if let Some(shown) = mark.split_once("<name>").and_then(|r| r.1.split_once("</name>")).map(|r| unescape(r.0.trim())) {
                g.alias(node, &shown, link.clone());
            }
            for (from, measure, unit) in [("diameter", "diameter", "km"), ("center_lon", "longitude", "deg"), ("center_lat", "latitude", "deg")] {
                if let Some(value) = field(mark, from).and_then(|v| v.parse::<f64>().ok()).filter(|v| measure != "diameter" || *v > 0.0) {
                    let n = Number { node, measure: measure.into(), value, unit: unit.into(), credit: link.clone() };
                    if !again || !g.numbers.contains(&n) {
                        g.numbers.push(n);
                    }
                }
            }
            if again {
                st.listed_twice += 1;
                continue;
            }
            g.key.extend(link.rsplit('/').next().map(|id| (node, "usgs", id.to_string())));
            st.features += 1;
        }
    }
    Ok((g, st))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_fields_and_kinds() {
        let m = "<SimpleData name=\"clean_name\">A &amp; B</SimpleData><SimpleData name=\"x\"></SimpleData>";
        assert_eq!(field(m, "clean_name").as_deref(), Some("A & B"));
        assert_eq!(field(m, "x"), None);
        assert_eq!(kind_of("Sinus, sinūs"), "sinus");
        assert_eq!(parse_bodies("# c\nMOON\tMoon\n"), vec![("MOON".to_string(), "Moon".to_string())]);
    }
}
