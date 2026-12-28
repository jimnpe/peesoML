//! What sort of thing an item is, as far as the words of an answer depend on it: a club is
//! founded, software is created, a genre emerges, a map is made.

/// Told from the last word of what Wikidata calls it ("country code top-level domain").
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Sort {
    /// Organisations, towns and anything else.
    #[default]
    Founded,
    Formed,
    Established,
    Created,
    Emerged,
    Built,
    Made,
    Painted,
    Written,
    Composed,
    /// Written, by tradition by someone: ancient and religious texts.
    Attributed,
}

use Sort::*;

const NAMES: [(Sort, &str); 11] =
    [(Founded, "founded"), (Formed, "formed"), (Established, "established"), (Created, "created"), (Emerged, "emerged"), (Built, "built"), (Made, "made"), (Painted, "painted"), (Written, "written"), (Composed, "composed"), (Attributed, "attributed")];

/// An organisation is founded whatever else it is ("website, business").
const ORGANISATION: [&str; 14] = ["agency", "institution", "ministry", "authority", "club", "business", "company", "enterprise", "organization", "organisation", "corporation", "manufacturer", "university", "party"];
const LAST: [(Sort, &[&str]); 9] = [
    (Formed, &["band", "group", "duo", "trio", "quartet", "orchestra"]),
    (Established, &["park", "reserve", "airport", "aerodrome", "stadium", "venue", "area", "county", "district", "province", "region", "oblast", "department", "borough", "parish", "powiat", "event", "event series", "order", "colony", "territory"]),
    (Created, &[
        "software", "system", "language", "website", "app", "application", "browser", "engine", "platform", "format", "protocol", "wiki", "edition", "database", "encyclopedia", "license", "game", "domain", "flag", "coat", "award", "awards", "prize",
        "medal", "decoration", "alphabet", "script", "day", "holiday", "observance", "brand", "trademark", "office", "position", "character", "currency", "standard", "library", "symbol", "emblem", "logo",
    ]),
    (Emerged, &["genre", "movement", "style", "subculture", "scene", "period", "dialect", "dance", "sport"]),
    (Built, &["skyscraper", "tower", "castle", "palace", "bridge", "building", "monument", "fort", "fortress", "dam", "mansion", "lighthouse", "canal", "wall", "gate", "villa", "statue", "ship", "arena", "arch", "mausoleum", "château", "road", "line", "plant", "structure", "ensemble", "track", "observatory"]),
    (Made, &["map", "chart", "globe", "sculpture", "manuscript", "catalogue", "tapestry"]),
    (Painted, &["painting", "fresco", "mural"]),
    (Written, &["book", "novel", "poem", "play", "text", "novella", "treatise", "essay", "epic", "epistle", "tale", "letter", "speech", "constitution", "anthem", "hymn", "treaty", "declaration", "statute", "act", "law", "creed"]),
    (Composed, &["composition", "opera", "symphony", "song", "ballet", "operetta"]),
];

const NOWHERE: [&str; 14] = ["currency", "language", "macrolanguage", "dialect", "people", "peoples", "tribe", "ceremony", "domain", "genre", "prize", "medal", "decoration", "religion"];

/// Words in the kind of an organisation, a place or a group of people.
const BODIES: [&str; 40] = [
    "country", "state", "city", "town", "village", "municipality", "commune", "settlement", "county", "district", "province", "region", "territory", "empire", "kingdom", "dynasty", "republic",
    "polity", "federation", "nation", "people", "family", "clan", "tribe", "group", "band", "team", "society", "association", "union", "league", "council", "committee", "assembly", "body", "foundation",
    "school", "church", "order", "military",
];

/// What happens has no author and no founder, and isn't founded.
const HAPPENS: [&str; 14] = ["crisis", "conflict", "war", "battle", "operation", "plan", "campaign", "revolution", "uprising", "rebellion", "protest", "disaster", "massacre", "assassination"];

impl Sort {
    /// Whether it is founded, formed or established. Its founding date isn't told: checked against
    /// Wikipedia, about a quarter of Wikidata's were wrong for companies, bands, places and
    /// everything else alike (DECISIONS 2026-12-27).
    pub fn is_founding(self) -> bool {
        matches!(self, Founded | Formed | Established)
    }

    /// Whether a date of beginning can be told of something of these kinds: only when a kind
    /// says what sort of thing it is, that sort isn't founded, and no kind could be an
    /// organisation, a place or a group ("historical country", "municipality", "dynasty").
    /// The catch-all "created" comes from the same Wikidata property as founding dates.
    pub fn date_is_told<'a>(kinds: impl Iterator<Item = &'a str> + Clone) -> bool {
        let words = |k: &str| k.to_lowercase().split([' ', '/', '-']).map(str::to_string).collect::<Vec<_>>();
        Self::told(kinds.clone()).is_some_and(|s| !s.is_founding()) && !kinds.into_iter().any(|k| words(k).iter().any(|w| BODIES.contains(&w.as_str()) || ORGANISATION.contains(&w.as_str())))
    }

    pub fn happens<'a>(mut kinds: impl Iterator<Item = &'a str>) -> bool {
        kinds.any(|k| HAPPENS.contains(&k.split(" of ").next().unwrap_or(k).rsplit(' ').next().unwrap_or(k)))
    }

    /// Whether something of these kinds is anywhere: a language, a people or an award isn't.
    pub fn has_a_place<'a>(mut kinds: impl Iterator<Item = &'a str>) -> bool {
        !kinds.any(|k| k.contains("ethnic group") || k.contains("recurring") || k.contains("award") || NOWHERE.contains(&k.rsplit(' ').next().unwrap_or(k)))
    }

    pub fn name(self) -> &'static str {
        NAMES.iter().find(|n| n.0 == self).expect("every sort is listed").1
    }

    pub fn read(name: &str) -> Self {
        NAMES.iter().find(|n| n.1 == name).map_or(Founded, |n| n.0)
    }

    /// From everything the item is said to be; the first kind that tells decides.
    pub fn of<'a>(kinds: impl Iterator<Item = &'a str> + Clone) -> Self {
        Self::told(kinds).unwrap_or(Founded)
    }

    /// The same, `None` when no kind tells.
    pub fn told<'a>(kinds: impl Iterator<Item = &'a str> + Clone) -> Option<Self> {
        // "County of Texas" is a county, "musical work/composition" a composition.
        let last = |k: &'a str| k.split(" of ").next().unwrap_or(k).split(" in ").next().unwrap_or(k).rsplit([' ', '/']).next().unwrap_or(k);
        if kinds.clone().any(|k| ORGANISATION.contains(&last(k))) {
            return Some(Founded);
        }
        kinds.into_iter().find_map(|k| match last(k) {
            "work" => ["literary", "written", "dramatic", "musical"].iter().find_map(|w| k.contains(w).then_some(if *w == "musical" { Composed } else { Written })),
            w => LAST.iter().find(|l| l.1.contains(&w)).map(|l| l.0),
        })
    }

    /// How it began, in the asker's own word where that fits: "was formed", "emerged".
    pub fn began(self, asked: Option<&str>) -> String {
        let fits: &[&str] = match self {
            Founded | Formed => &["founded", "established", "created", "formed", "started"],
            Established => &["founded", "established", "created", "formed"],
            Created => &["created", "established", "started", "formed"],
            Written | Attributed | Made | Composed => &["created"],
            Built => &["started"],
            _ => &[],
        };
        match asked.filter(|a| fits.contains(a)) {
            Some(a) => format!("was {a}"),
            None if self == Emerged => "emerged".into(),
            None if self == Attributed => "was written".into(),
            None => format!("was {}", self.name()),
        }
    }

    /// What was done by its maker, in the asker's own word where that fits: "established".
    pub fn done(self, asked: Option<&'static str>, shared: bool) -> &'static str {
        let said = self.did(shared);
        asked.filter(|a| said == "founded" && ["established", "created", "started"].contains(a)).unwrap_or(said)
    }

    /// What its maker did: "founded", with others "co-founded"; software is "created" either way.
    pub fn did(self, shared: bool) -> &'static str {
        match self {
            Founded | Formed | Established | Built if shared => "co-founded",
            Founded | Formed | Established | Built => "founded",
            Emerged => "started",
            other => other.name(),
        }
    }

    /// Whether its author wrote it: not of software, a map or a flag.
    pub fn is_written(self) -> bool {
        matches!(self, Founded | Written | Established | Attributed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_date_of_beginning_only_for_known_things() {
        let told = |k: &[&str]| Sort::date_is_told(k.iter().copied());
        assert!(told(&["painting"]) && told(&["operating system"]) && told(&["national flag"]) && told(&["skyscraper"]));
        for k in [&[""][..], &["historical country"], &["municipality of the Czech Republic"], &["dynasty"], &["thing"], &["website", "business"], &["rock band"], &["software", "company"]] {
            assert!(!told(k), "{k:?}");
        }
    }

    #[test]
    fn the_verb_fits_the_thing() {
        for (kinds, sort, began, by) in [
            (&["association football club"][..], Founded, "was founded", "co-founded"),
            (&["content management system", "free software"], Created, "was created", "created"),
            (&["website", "business"], Founded, "was founded", "co-founded"),
            (&["music genre"], Emerged, "emerged", "started"),
            (&["country code top-level domain"], Created, "was created", "created"),
            (&["national flag"], Created, "was created", "created"),
            (&["map"], Made, "was made", "made"),
            (&["county of Texas"], Established, "was established", "co-founded"),
            (&["literary work"], Written, "was written", "written"),
            (&["musical work/composition"], Composed, "was composed", "composed"),
            (&["video game developer"], Founded, "was founded", "co-founded"),
        ] {
            let got = Sort::of(kinds.iter().copied());
            assert_eq!((got, got.began(None).as_str(), got.did(true)), (sort, began, by), "{kinds:?}");
            assert_eq!(Sort::read(got.name()), got);
        }
        assert_eq!((Founded.began(Some("formed")), Emerged.began(Some("founded")), Created.began(Some("founded"))), ("was formed".into(), "emerged".into(), "was created".into()));
    }
}
