//! Facts from Wikidata that aren't told.

use crate::{Fact, Prop};

/// Wikidata properties whose statements aren't told, and the facts they give: checked against the
/// English Wikipedia article, too many were wrong (DECISIONS 2026-12-27 and 2026-12-28). The same
/// facts read on a page, whose source is the page's address, are told. Such facts are still kept
/// in the item for checks that say nothing of them (`Item::known`): that someone has died, or was
/// born too long ago to be living.
const UNTOLD: [(&str, &[Prop]); 5] = [
    // Founding and other dates of beginning ("created", "built", "written").
    ("P571", &[Prop::Founded]),
    ("P570", &[Prop::Died]),
    ("P112", &[Prop::Founder, Prop::Started]),
    ("P569", &[Prop::Born]),
    ("P19", &[Prop::BornIn]),
];

impl Prop {
    /// Whether this fact is never told from Wikidata (`UNTOLD`).
    pub fn is_untold(self) -> bool {
        UNTOLD.iter().any(|u| u.1.contains(&self))
    }
}

impl Fact {
    /// Whether it comes from a Wikidata statement that isn't told (`UNTOLD`).
    pub fn is_untold(&self) -> bool {
        let from = self.source.split(' ').next().unwrap_or("");
        UNTOLD.iter().any(|u| u.0 == from && u.1.contains(&self.prop))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn births_and_birthplaces_only_from_a_page() {
        let f = |p: Prop, source: &str| Fact::new(p, "x", source).is_untold();
        assert!(f(Prop::Born, "P569 statement Q1$a") && f(Prop::BornIn, "P19 statement Q1$b"));
        assert!(!f(Prop::Born, "https://en.wikipedia.org/wiki/Ada_Blick") && !f(Prop::BornIn, "https://en.wikipedia.org/wiki/Ada_Blick"));
    }
}
