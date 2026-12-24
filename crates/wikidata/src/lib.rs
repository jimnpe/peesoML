//! Wikidata import: an IT and computing subset of Wikidata, fetched with bounded, rate-limited
//! SPARQL queries to the Wikidata Query Service, cached as the service's own TSV answers, and
//! compiled offline into a removable `wikidata.hdc` image.
//!
//! Only `fetch` touches the network. `compile` reads the cache alone, so the image can be
//! rebuilt with the network off. Wikidata is CC0 1.0; every fact still keeps the item ID and
//! statement ID it came from, so it can be checked.

pub mod compile;
pub mod fetch;
pub mod sparql;
pub mod wide;
pub mod wide_build;
pub mod wide_compile;
mod wide_founders;
mod wide_places;
pub mod wide_read;

use storage_mmap::Relation;

/// The properties imported, as (Wikidata property, relation, edge goes item → value?).
/// `has cause` (P828) is stored the other way round: the cause causes the item.
pub const PROPERTIES: [(&str, Relation, bool); 6] = [
    ("P31", Relation::IsA, true),
    ("P279", Relation::IsA, true),
    ("P361", Relation::PartOf, true),
    ("P366", Relation::UsedFor, true),
    ("P828", Relation::Causes, false),
    ("P1542", Relation::Causes, true),
];

/// The relation and direction a property maps to.
pub fn mapping(property: &str) -> Option<(Relation, bool)> {
    PROPERTIES.iter().find(|p| p.0 == property).map(|p| (p.1, p.2))
}

/// One root of the subset: a class whose subclasses (and, optionally, notable instances) are
/// imported, or a class whose instances are left out (`exclude`).
#[derive(Clone, Debug, PartialEq)]
pub struct Root {
    pub qid: String,
    /// The English label the class must have (checked against the service before use).
    pub label: String,
    /// Also import instances with at least this many sitelinks (0 = subclasses only).
    pub min_sitelinks: u32,
    pub exclude: bool,
}

/// Reads `roots.tsv`: `qid<TAB>label<TAB>include|exclude<TAB>min_sitelinks`, `#` comments.
pub fn parse_roots(text: &str) -> Vec<Root> {
    text.lines()
        .filter(|l| !l.trim().is_empty() && !l.starts_with('#'))
        .filter_map(|l| {
            let c: Vec<&str> = l.split('\t').map(str::trim).collect();
            let qid = c.first().filter(|q| q.starts_with('Q'))?;
            Some(Root {
                qid: (*qid).to_string(),
                label: c.get(1).copied().unwrap_or("").to_string(),
                exclude: c.get(2).is_some_and(|k| *k == "exclude"),
                min_sitelinks: c.get(3).and_then(|n| n.parse().ok()).unwrap_or(0),
            })
        })
        .collect()
}

/// Is `text` a non-empty list of item IDs, one per line?
pub fn is_qid_list(text: &str) -> bool {
    !text.trim().is_empty() && text.lines().all(sparql::is_qid)
}

/// FNV-1a over an entity URI (same scheme as the LOD compiler), never 0.
pub fn concept_id(key: &str) -> u64 {
    let mut hash = 0xCBF2_9CE4_8422_2325u64;
    for &b in key.as_bytes() {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x0100_0000_01B3);
    }
    hash.max(1)
}

/// A concept name as the answers look it up: lower case, single spaces.
pub fn normalize(label: &str) -> String {
    label.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_roots_and_maps_properties() {
        let r = parse_roots("# c\nQ9135\toperating system\tinclude\t10\nQ7889\tvideo game\texclude\n");
        assert_eq!(r.len(), 2);
        assert_eq!((r[0].min_sitelinks, r[0].exclude, r[1].exclude), (10, false, true));
        assert_eq!(mapping("P828"), Some((Relation::Causes, false)));
        assert_eq!(mapping("P17"), None);
        assert_eq!(normalize("  Transmission   Control Protocol"), "transmission control protocol");
    }
}
