//! The Wikidata properties the solar graph uses, each checked against its English label before
//! anything is fetched.

use storage_mmap::Relation;

/// What a property gives.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    /// A link to another item: exact name, the image's own relation, item → value?
    Link(&'static str, Relation, bool),
    /// A number, by what it measures.
    Number(&'static str),
    /// Text: another name.
    Alias,
    /// An ID in another catalogue. This is the answer key: it goes to `<image>.key`, which the
    /// matcher never reads.
    Key(&'static str),
    /// A point on a body.
    Point,
}

pub const PROPERTIES: [(&str, &str, Kind); 23] = [
    ("P31", "instance of", Kind::Link("IsA", Relation::IsA, true)),
    ("P279", "subclass of", Kind::Link("IsA", Relation::IsA, true)),
    ("P361", "part of", Kind::Link("PartOf", Relation::PartOf, true)),
    ("P397", "parent astronomical body", Kind::Link("Orbits", Relation::RelatedTo, true)),
    ("P398", "child astronomical body", Kind::Link("Orbits", Relation::RelatedTo, false)),
    ("P376", "located on astronomical body", Kind::Link("OnBody", Relation::AtLocation, true)),
    ("P138", "named after", Kind::Link("NamedAfter", Relation::RelatedTo, true)),
    ("P61", "discoverer or inventor", Kind::Link("DiscoveredBy", Relation::RelatedTo, true)),
    ("P196", "minor planet group", Kind::Link("InGroup", Relation::RelatedTo, true)),
    ("P744", "asteroid family", Kind::Link("InFamily", Relation::RelatedTo, true)),
    ("P137", "operator", Kind::Link("OperatedBy", Relation::RelatedTo, true)),
    ("P2120", "radius", Kind::Number("radius")),
    ("P2386", "diameter", Kind::Number("diameter")),
    ("P2067", "mass", Kind::Number("mass")),
    ("P2146", "orbital period", Kind::Number("period")),
    ("P2233", "semi-major axis of an orbit", Kind::Number("axis")),
    ("P1096", "orbital eccentricity", Kind::Number("eccentricity")),
    ("P2045", "orbital inclination", Kind::Number("inclination")),
    ("P490", "provisional designation", Kind::Alias),
    ("P625", "coordinate location", Kind::Point),
    ("P716", "JPL Small-Body Database SPK-ID", Kind::Key("jpl")),
    ("P5736", "Minor Planet Center body ID", Kind::Key("mpc")),
    ("P2824", "Gazetteer of Planetary Nomenclature ID", Kind::Key("usgs")),
];

pub fn kind(property: &str) -> Option<Kind> {
    PROPERTIES.iter().find(|p| p.0 == property).map(|p| p.2)
}

/// Units as Wikidata names them → (our unit, factor), read from Wikidata's own conversion
/// factors on 2026-12-24. A number in any other unit is dropped
/// and counted, never guessed.
pub fn unit(measure: &str, qid: &str) -> Option<(&'static str, f64)> {
    match (measure, qid) {
        ("radius" | "diameter" | "axis", "Q828224") => Some(("km", 1.0)),
        ("radius" | "diameter" | "axis", "Q11573") => Some(("km", 0.001)),
        ("axis", "Q1811") => Some(("km", 149_597_870.7)),
        ("mass", "Q11570") => Some(("kg", 1.0)),
        ("mass", "Q191118") => Some(("kg", 1e3)),
        ("mass", "Q1770733") => Some(("kg", 1e9)),
        ("mass", "Q2612219") => Some(("kg", 1e12)),
        ("mass", "Q2655272") => Some(("kg", 1e15)),
        ("mass", "Q14754979") => Some(("kg", 1e18)),
        ("mass", "Q613726") => Some(("kg", 1e21)),
        ("period", "Q573") => Some(("d", 1.0)),
        ("period", "Q577" | "Q217208") => Some(("d", 365.25)),
        ("period", "Q25235") => Some(("d", 1.0 / 24.0)),
        ("period", "Q7727") => Some(("d", 1.0 / 1_440.0)),
        ("period", "Q11574") => Some(("d", 1.0 / 86_400.0)),
        ("eccentricity", "Q199") => Some(("1", 1.0)),
        ("inclination", "Q28390") => Some(("deg", 1.0)),
        _ => None,
    }
}
