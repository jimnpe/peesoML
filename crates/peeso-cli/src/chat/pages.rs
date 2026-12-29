//! Where a look-up gets its pages: the sites, through the polite fetcher. In a debug build,
//! `PEESO_TEST_PAGES=<dir>` answers from saved pages instead and notes every address asked
//! for in `<dir>/sent`, so a test sees what would have left the machine. Release builds have
//! no such switch.

use online::fetch::{Fetcher, HttpFetcher};

pub fn fetcher() -> Box<dyn Fetcher + Send> {
    #[cfg(debug_assertions)]
    if let Some(dir) = std::env::var_os("PEESO_TEST_PAGES") {
        return Box::new(saved::Saved(dir.into()));
    }
    Box::new(HttpFetcher::new())
}

#[cfg(debug_assertions)]
mod saved {
    use std::io::Write;
    use std::path::PathBuf;

    use fs_err as fs;
    use online::fetch::{Fetcher, Page, Refusal};

    pub struct Saved(pub PathBuf);

    impl Saved {
        fn note(&self, url: &str) -> Result<(), Refusal> {
            let file = fs::OpenOptions::new().create(true).append(true).open(self.0.join("sent"));
            file.and_then(|mut f| writeln!(f, "{url}")).map_err(|e| Refusal::Network(e.to_string()))
        }
    }

    impl Fetcher for Saved {
        /// `…/wiki/Ada_Blick` is read from `<dir>/Ada_Blick.html`; with no such file, no page.
        fn fetch(&mut self, url: &str) -> Result<Page, Refusal> {
            self.note(url)?;
            let name = url.rsplit('/').next().unwrap_or_default();
            let html = fs::read(self.0.join(format!("{name}.html"))).map_err(|_| Refusal::Http(404))?;
            Ok(Page { url: url.to_string(), html })
        }

        /// A search that finds nothing.
        fn fetch_json(&mut self, url: &str) -> Result<Page, Refusal> {
            self.note(url)?;
            Ok(Page { url: url.to_string(), html: b"[\"\",[],[],[]]".to_vec() })
        }
    }
}
