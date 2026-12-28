//! When a reply of `serve --api` ends in a line that names its sources (`--source-line`). Only that
//! line depends on it: asking for the source always works, and the field `sources` always has them.

use std::collections::HashSet;

use answer::{Due, short};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Cite {
    /// For what was read online, what is said with a doubt, and what its sources disagree on.
    WhenNeeded,
    /// Under every fact from a source.
    Always,
    #[default]
    Never,
}

impl Cite {
    pub const NAMES: [(&str, Self); 3] = [("when-needed", Self::WhenNeeded), ("always", Self::Always), ("never", Self::Never)];

    /// "on" and "off" are what "always" and "never" were called before.
    pub fn named(name: &str) -> Option<Self> {
        let name = match name {
            "on" => "always",
            "off" => "never",
            n => n,
        };
        Self::NAMES.iter().find(|n| n.0 == name).map(|n| n.1)
    }

    pub fn name(self) -> &'static str {
        Self::NAMES.iter().find(|n| n.1 == self).map_or("", |n| n.0)
    }

    /// The line for a reply, unless it names its sources itself.
    pub fn line(self, due: Due, text: &str, sources: &[String]) -> Option<String> {
        let wanted = match self {
            Self::Never => false,
            Self::Always => due > Due::No,
            Self::WhenNeeded => due > Due::Plain,
        };
        if !wanted {
            return None;
        }
        let each = due == Due::Each;
        let low = text.to_lowercase();
        let mut seen = HashSet::new();
        let names: Vec<(String, bool)> = sources.iter().map(|s| (short(s, each), low.contains(&s.to_lowercase()))).filter(|(n, _)| !n.is_empty() && seen.insert(n.clone())).collect();
        // A page is known by its address, the rest by name.
        let in_text = |(n, whole): &(String, bool)| *whole || low.contains(&n.rsplit("read online: ").next().unwrap_or(n).to_lowercase());
        // When they disagree, one of them named is not enough.
        let said = if each { names.iter().all(in_text) } else { names.iter().any(in_text) };
        if names.is_empty() || said {
            return None;
        }
        let list: Vec<&str> = names.iter().map(|n| n.0.as_str()).collect();
        Some(format!("{}: {}", if list.len() == 1 { "Source" } else { "Sources" }, list.join(if each { "; " } else { ", " })))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(c: Cite, due: Due, text: &str, s: &[&str]) -> Option<String> {
        c.line(due, text, &s.iter().map(ToString::to_string).collect::<Vec<_>>())
    }

    #[test]
    fn a_source_is_named_shortly_and_once() {
        let of = |text: &str, s: &[&str]| of(Cite::Always, Due::Plain, text, s);
        assert_eq!(of("x", &["Wikidata (CC0 1.0): Q90 P131", "Wikidata (CC0 1.0): Q90 P17"]).as_deref(), Some("Source: Wikidata"));
        assert_eq!(of("x", &["ConceptNet 5.7 (Verbosity; CC BY 4.0)", "a pack v1 (AGPL-3.0 (part of it)) [line 2]"]).as_deref(), Some("Sources: ConceptNet 5.7, a pack v1"));
        assert_eq!(of("Wikidata says x", &["Wikidata (CC0 1.0)"]), None);
        assert_eq!(of("x", &[]), None);
    }

    #[test]
    fn each_mode_names_what_it_should() {
        let s = ["ConceptNet 5.7 (Verbosity; CC BY 4.0)", "ConceptNet 5.7 (WordNet; CC BY 4.0)"];
        for (due, needed, always) in [(Due::No, false, false), (Due::Plain, false, true), (Due::Needed, true, true), (Due::Each, true, true)] {
            let shown = |c| of(c, due, "x", &s).is_some();
            assert_eq!((shown(Cite::WhenNeeded), shown(Cite::Always), shown(Cite::Never)), (needed, always, false), "{due:?}");
        }
        assert_eq!(of(Cite::WhenNeeded, Due::Each, "x", &s).as_deref(), Some("Sources: ConceptNet 5.7 (Verbosity); ConceptNet 5.7 (WordNet)"));
        assert!(of(Cite::WhenNeeded, Due::Each, "from ConceptNet 5.7 (Verbosity; CC BY 4.0)", &s).is_some(), "one of two is not both");
        assert_eq!(of(Cite::WhenNeeded, Due::Each, &format!("from {} and {}", s[0], s[1]), &s), None);
    }

    #[test]
    fn a_page_is_named_unless_the_reply_has_it() {
        let page = "read online, not yet confirmed: https://en.wikipedia.org/wiki/Wug https://en.wikipedia.org/wiki/Wug";
        assert_eq!(of(Cite::WhenNeeded, Due::Needed, "Wug was born in 1901.", &[page]).as_deref(), Some("Source: Wikipedia, read online: https://en.wikipedia.org/wiki/Wug"));
        assert_eq!(of(Cite::WhenNeeded, Due::Needed, "x [read online https://en.wikipedia.org/wiki/Wug]", &[page]), None);
    }

    #[test]
    fn the_old_switch_still_works() {
        assert_eq!(["on", "off", "when-needed", "yes"].map(Cite::named), [Some(Cite::Always), Some(Cite::Never), Some(Cite::WhenNeeded), None]);
        assert!(Cite::NAMES.iter().all(|(n, c)| c.name() == *n));
    }
}
