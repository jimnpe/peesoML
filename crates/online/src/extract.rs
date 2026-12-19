//! Main text and metadata from a page, behind our own small interface (`MainText`) so the
//! extractor can be swapped. The first one is `trafilatura-rust` 0.2.0 (Apache-2.0, a port
//! of the Python trafilatura library), pinned in Cargo.toml.

use std::time::{Duration, Instant};

use trafilatura_rust::{Call, Extractor, Input, Options};

/// What an extractor gives back. `text` lives only as long as fact extraction needs it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Extracted {
    pub text: String,
    pub title: Option<String>,
    pub author: Option<String>,
    pub date: Option<String>,
    pub site: Option<String>,
    pub licence: Option<String>,
}

/// Turns an HTML page into its main text plus metadata. `None` when nothing usable is found.
pub trait MainText {
    fn name(&self) -> &'static str;
    fn extract(&self, html: &[u8], url: &str) -> Option<Extracted>;
}

pub struct Trafilatura {
    extractor: Extractor,
}

impl Default for Trafilatura {
    fn default() -> Self {
        Self::new()
    }
}

impl Trafilatura {
    pub fn new() -> Self {
        Self { extractor: Options::new().with_metadata(true).build() }
    }
}

impl MainText for Trafilatura {
    fn name(&self) -> &'static str {
        "trafilatura-rust 0.2.0"
    }

    fn extract(&self, html: &[u8], url: &str) -> Option<Extracted> {
        let input = Input::bytes(html).url(url);
        // A bounded call: a pathological page can't hold the reader for long.
        let call = Call::default().deadline(Instant::now() + Duration::from_secs(10));
        let doc = self.extractor.bare_extraction(&input, &call).ok()?;
        let text = doc.text.or(doc.raw_text).unwrap_or_default();
        (!text.trim().is_empty()).then_some(Extracted {
            text,
            title: doc.title,
            author: doc.author,
            date: doc.date,
            site: doc.sitename.or(doc.hostname),
            licence: doc.license,
        })
    }
}
