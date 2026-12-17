//! Where book files come from: an official Gutenberg mirror over HTTPS (rate-limited, with
//! a clear User-Agent) or a local directory filled by `rsync` from an official mirror.
//! Never the gutenberg.org website pages.

use std::io::{self, Read};
use std::path::PathBuf;
use std::thread;
use std::time::{Duration, Instant};

/// Identifies us to mirror operators. Override with `--user-agent`.
pub const DEFAULT_USER_AGENT: &str =
    "peesoML-wonder/0.1 (offline book reader; one request every 2 s)";
/// Official HTTPS mirror of the main collection (listed in MIRRORS.ALL).
pub const DEFAULT_MIRROR: &str = "https://gutenberg.pglaf.org/";
/// Offline catalogs, which Gutenberg's robot policy asks automated tools to use.
pub const CATALOG_CSV_URL: &str = "https://www.gutenberg.org/cache/epub/feeds/pg_catalog.csv.gz";
pub const RDF_ARCHIVE_URL: &str = "https://www.gutenberg.org/cache/epub/feeds/rdf-files.tar.bz2";
/// Matches the `wget -w 2` pause in Gutenberg's robot policy.
pub const DEFAULT_MIN_INTERVAL: Duration = Duration::from_secs(2);

/// The main collection keeps eBook 12345 under `1/2/3/4/12345/`; ids below 10 use `0/<id>/`.
pub fn mirror_dir(id: u32) -> String {
    let digits = id.to_string();
    let prefix = &digits[..digits.len() - 1];
    let parents = if prefix.is_empty() {
        "0".to_string()
    } else {
        prefix.chars().map(String::from).collect::<Vec<_>>().join("/")
    };
    format!("{parents}/{digits}")
}

/// Candidate plain-text files in preference order: UTF-8 (`-0`), ASCII, Latin-1 (`-8`).
pub fn candidate_paths(id: u32) -> [(String, bool); 3] {
    let dir = mirror_dir(id);
    [
        (format!("{dir}/{id}-0.txt"), false),
        (format!("{dir}/{id}.txt"), false),
        (format!("{dir}/{id}-8.txt"), true),
    ]
}

/// Decodes book bytes. Latin-1 files map byte-for-byte; others are UTF-8 with a Latin-1
/// fallback for the many old files that are not valid UTF-8.
pub fn decode_text(bytes: &[u8], latin1: bool) -> String {
    if !latin1 && let Ok(s) = std::str::from_utf8(bytes) {
        return s.to_string();
    }
    bytes.iter().map(|&b| char::from(b)).collect()
}

/// A place to get one book's raw text from.
pub trait BookSource {
    /// Returns the decoded text, `Ok(None)` if no text file exists, or an error to retry later.
    fn fetch_text(&mut self, id: u32, max_bytes: u64) -> io::Result<Option<String>>;
}

/// Enforces a minimum gap between requests.
pub struct RateLimiter {
    min_interval: Duration,
    last: Option<Instant>,
}

impl RateLimiter {
    pub fn new(min_interval: Duration) -> Self {
        Self { min_interval, last: None }
    }

    pub fn wait(&mut self) {
        if let Some(last) = self.last {
            let since = last.elapsed();
            if since < self.min_interval {
                thread::sleep(self.min_interval - since);
            }
        }
        self.last = Some(Instant::now());
    }
}

/// Rate-limited HTTPS client with a fixed User-Agent. Single connection, single thread.
pub struct HttpClient {
    agent: ureq::Agent,
    limiter: RateLimiter,
}

fn other<E: std::fmt::Display>(e: E) -> io::Error {
    io::Error::other(e.to_string())
}

impl HttpClient {
    pub fn new(user_agent: &str, min_interval: Duration) -> Self {
        let config = ureq::Agent::config_builder()
            .user_agent(user_agent)
            .timeout_global(Some(Duration::from_secs(600)))
            .http_status_as_error(false)
            .build();
        Self { agent: config.into(), limiter: RateLimiter::new(min_interval) }
    }

    /// GETs `url` and hands the body to `consume`. Returns `Ok(None)` on 404/410.
    pub fn get<T>(
        &mut self,
        url: &str,
        consume: impl FnOnce(&mut dyn Read) -> io::Result<T>,
    ) -> io::Result<Option<T>> {
        self.limiter.wait();
        let mut resp = self.agent.get(url).call().map_err(other)?;
        match resp.status().as_u16() {
            200 => {
                let mut reader = resp.body_mut().as_reader();
                consume(&mut reader).map(Some)
            }
            404 | 410 => Ok(None),
            code => Err(io::Error::other(format!("HTTP {code} for {url}"))),
        }
    }
}

/// Reads books from an official mirror over HTTPS.
pub struct HttpMirror {
    pub base_url: String,
    pub client: HttpClient,
}

impl BookSource for HttpMirror {
    fn fetch_text(&mut self, id: u32, max_bytes: u64) -> io::Result<Option<String>> {
        let base = self.base_url.trim_end_matches('/');
        for (path, latin1) in candidate_paths(id) {
            let url = format!("{base}/{path}");
            let body = self.client.get(&url, |r| {
                let mut buf = Vec::new();
                r.take(max_bytes).read_to_end(&mut buf)?;
                Ok(buf)
            })?;
            if let Some(bytes) = body {
                return Ok(Some(decode_text(&bytes, latin1)));
            }
        }
        Ok(None)
    }
}

/// Reads books from a local copy made with `rsync` from an official mirror.
pub struct LocalMirror {
    pub root: PathBuf,
}

impl BookSource for LocalMirror {
    fn fetch_text(&mut self, id: u32, max_bytes: u64) -> io::Result<Option<String>> {
        for (path, latin1) in candidate_paths(id) {
            let full = self.root.join(path);
            if full.is_file() {
                let mut buf = Vec::new();
                std::fs::File::open(full)?.take(max_bytes).read_to_end(&mut buf)?;
                return Ok(Some(decode_text(&buf, latin1)));
            }
        }
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mirror_layout_matches_gutenberg() {
        assert_eq!(mirror_dir(12345), "1/2/3/4/12345");
        assert_eq!(mirror_dir(2009), "2/0/0/2009");
        assert_eq!(mirror_dir(7), "0/7");
        assert_eq!(candidate_paths(11)[2].0, "1/11/11-8.txt");
    }

    #[test]
    fn decodes_latin1_and_bad_utf8() {
        assert_eq!(decode_text(&[0x63, 0x61, 0x66, 0xe9], true), "café");
        assert_eq!(decode_text(&[0x63, 0x61, 0x66, 0xe9], false), "café");
        assert_eq!(decode_text("café".as_bytes(), false), "café");
    }
}
