//! Main text and metadata from a page, behind our own small interface (`MainText`) so the
//! extractor can be swapped. The first one is `trafilatura-rust` 0.2.0 (Apache-2.0, a port
//! of the Python trafilatura library), pinned in Cargo.toml. `Legible` (legible 0.5.1, a port of
//! Mozilla's Readability.js, Apache-2.0) is the fallback: `WithFallback` uses it when the first
//! extractor finds nothing or less than `FALLBACK_BELOW` characters.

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

/// Main text shorter than this sends the page to the fallback extractor.
pub const FALLBACK_BELOW: usize = 500;

/// legible 0.5.1 (Readability.js port). Its plain text keeps block breaks as new lines.
#[derive(Default)]
pub struct Legible;

impl MainText for Legible {
    fn name(&self) -> &'static str {
        "legible 0.5.1"
    }

    fn extract(&self, html: &[u8], url: &str) -> Option<Extracted> {
        let html = String::from_utf8_lossy(html);
        let a = legible::parse(&html, Some(url).filter(|u| u.starts_with("http")), None).ok()?;
        let text = a.text_content.lines().map(str::trim).filter(|l| !l.is_empty()).collect::<Vec<_>>().join("\n");
        (!text.is_empty()).then(|| Extracted {
            text,
            title: Some(a.title).filter(|t| !t.is_empty()),
            author: a.byline,
            date: a.published_time,
            site: a.site_name,
            licence: None,
        })
    }
}

/// The first extractor, and the second when the first finds too little.
pub struct WithFallback<A: MainText, B: MainText> {
    pub first: A,
    pub second: B,
    /// Pages the second extractor was used for (counted for reports).
    pub used: std::cell::Cell<usize>,
}

impl<A: MainText, B: MainText> WithFallback<A, B> {
    pub fn new(first: A, second: B) -> Self {
        Self { first, second, used: std::cell::Cell::new(0) }
    }
}

impl<A: MainText, B: MainText> MainText for WithFallback<A, B> {
    fn name(&self) -> &'static str {
        "trafilatura-rust 0.2.0, falling back to legible 0.5.1"
    }

    fn extract(&self, html: &[u8], url: &str) -> Option<Extracted> {
        let a = self.first.extract(html, url);
        if a.as_ref().is_some_and(|d| d.text.chars().count() >= FALLBACK_BELOW) {
            return a;
        }
        match self.second.extract(html, url) {
            Some(mut b) if b.text.chars().count() > a.as_ref().map_or(0, |d| d.text.chars().count()) => {
                self.used.set(self.used.get() + 1);
                if let Some(a) = a {
                    b.title = b.title.or(a.title);
                    b.site = b.site.or(a.site);
                    b.licence = b.licence.or(a.licence);
                }
                Some(b)
            }
            _ => a,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fixed(&'static str, usize);
    impl MainText for Fixed {
        fn name(&self) -> &'static str {
            self.0
        }
        fn extract(&self, _: &[u8], _: &str) -> Option<Extracted> {
            (self.1 > 0).then(|| Extracted { text: "x".repeat(self.1), title: Some(self.0.into()), ..Extracted::default() })
        }
    }

    #[test]
    fn falls_back_only_when_the_first_finds_too_little() {
        let f = WithFallback::new(Fixed("first", 800), Fixed("second", 2000));
        assert_eq!(f.extract(b"", "u").unwrap().title.as_deref(), Some("first"));
        let f = WithFallback::new(Fixed("first", 100), Fixed("second", 2000));
        let d = f.extract(b"", "u").unwrap();
        assert_eq!((d.text.len(), d.title.as_deref(), f.used.get()), (2000, Some("second"), 1));
        let f = WithFallback::new(Fixed("first", 0), Fixed("second", 0));
        assert!(f.extract(b"", "u").is_none());
        let html = b"<html><head><title>T</title></head><body><article><p>Btrfs is a modern copy-on-write file system for Linux that many people use every day for their data.</p><p>It has snapshots, checksums and compression, which make it a good choice for many desktop and server systems.</p></article></body></html>";
        assert!(Legible.extract(html, "https://wiki.archlinux.org/title/Btrfs").unwrap().text.starts_with("Btrfs is a modern"));
    }
}
