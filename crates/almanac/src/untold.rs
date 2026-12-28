//! Facts from Wikidata that aren't told.

use crate::{Fact, Prop};

/// Wikidata properties whose statements aren't told, and the facts they give: checked against the
/// English Wikipedia article, too many were wrong (DECISIONS 2026-12-27 and 2026-12-28). The same
/// facts read on a page, whose source is the page's address, are told.
const UNTOLD: [(&str, &[Prop]); 3] = [
    // Founding and other dates of beginning ("created", "built", "written").
    ("P571", &[Prop::Founded]),
    ("P570", &[Prop::Died]),
    ("P112", &[Prop::Founder, Prop::Started]),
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
