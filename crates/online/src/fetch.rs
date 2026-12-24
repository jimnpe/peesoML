//! A polite page fetcher: robots.txt is read once per site and obeyed; at most one request per
//! site every few seconds (longer if robots.txt asks); a clear User-Agent; connect and total
//! timeouts; a size limit; HTML only; http(s) only; few redirects. The page comes back as
//! bytes in memory only and is dropped by the caller after extraction.

use std::collections::HashMap;
use std::io::{self, Read};
use std::thread;
use std::time::{Duration, Instant};

use crate::robots::Robots;

/// Product token used for robots.txt groups.
pub const AGENT_TOKEN: &str = "peesoML";
pub const USER_AGENT: &str = "peesoML/0.1 (personal assistant reading single pages on request; obeys robots.txt; one request per site every 5 s)";
pub const MIN_GAP: Duration = Duration::from_secs(5);
/// Largest page read (bytes); bigger pages are refused.
pub const MAX_BYTES: u64 = 2 << 20;

/// A fetched HTML page (never written to disk by peesoML).
#[derive(Clone, Debug)]
pub struct Page {
    pub url: String,
    pub html: Vec<u8>,
}

/// Why a page was not fetched.
#[derive(Debug, PartialEq)]
pub enum Refusal {
    BadUrl,
    Robots,
    NotHtml(String),
    TooBig,
    Http(u16),
    Network(String),
}

impl Refusal {
    /// There is no such page; anything else may be different another time.
    pub fn is_missing(&self) -> bool {
        matches!(self, Self::Http(404 | 410) | Self::BadUrl | Self::Robots | Self::NotHtml(_) | Self::TooBig)
    }
}

impl std::fmt::Display for Refusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::BadUrl => write!(f, "not an http(s) URL"),
            Self::Robots => write!(f, "robots.txt disallows it"),
            Self::NotHtml(t) => write!(f, "not HTML ({t})"),
            Self::TooBig => write!(f, "larger than {MAX_BYTES} bytes"),
            Self::Http(c) => write!(f, "HTTP {c}"),
            Self::Network(e) => write!(f, "network error: {e}"),
        }
    }
}

/// Something that gives pages (the polite HTTP fetcher, or saved pages in tests).
pub trait Fetcher {
    fn fetch(&mut self, url: &str) -> Result<Page, Refusal>;
    /// A JSON answer from a site's documented API (search), with the same politeness.
    fn fetch_json(&mut self, url: &str) -> Result<Page, Refusal> {
        Err(Refusal::NotHtml(format!("no JSON fetching here ({url})")))
    }
}

/// Largest JSON answer accepted from a search API.
pub const MAX_JSON_BYTES: u64 = 256 << 10;

/// `(scheme://host, path-with-query)` of an http(s) URL.
pub fn split_url(url: &str) -> Option<(String, String)> {
    let (scheme, rest) = url.split_once("://")?;
    if !matches!(scheme, "http" | "https") {
        return None;
    }
    let (host, path) = rest.find('/').map_or((rest, "/"), |i| (&rest[..i], &rest[i..]));
    let path = path.split('#').next().unwrap_or("/");
    (!host.is_empty()).then(|| (format!("{scheme}://{}", host.to_lowercase()), path.to_string()))
}

pub struct HttpFetcher {
    agent: ureq::Agent,
    robots: HashMap<String, Robots>,
    last: HashMap<String, Instant>,
    gap: Duration,
}

impl Default for HttpFetcher {
    fn default() -> Self {
        Self::new()
    }
}

impl HttpFetcher {
    pub fn new() -> Self {
        Self::with(USER_AGENT, 30, MIN_GAP)
    }

    /// For the one request of a country lookup: a User-Agent that doesn't name peesoML (in a
    /// crisis the request alone would say too much), a short timeout, and no pause between
    /// robots.txt and the request.
    pub fn for_country() -> Self {
        Self::with("country-lookup/1", 5, Duration::ZERO)
    }

    fn with(user_agent: &str, seconds: u64, gap: Duration) -> Self {
        let config = ureq::Agent::config_builder()
            .user_agent(user_agent)
            .timeout_connect(Some(Duration::from_secs(seconds.min(10))))
            .timeout_global(Some(Duration::from_secs(seconds)))
            .max_redirects(3)
            .http_status_as_error(false)
            .build();
        Self { agent: config.into(), robots: HashMap::new(), last: HashMap::new(), gap }
    }

    fn wait(&mut self, site: &str) {
        let delay = self.robots.get(site).and_then(|r| r.crawl_delay).map_or(self.gap, |d| self.gap.max(Duration::from_secs_f32(d.min(60.0))));
        if let Some(last) = self.last.get(site)
            && last.elapsed() < delay
        {
            thread::sleep(delay - last.elapsed());
        }
        self.last.insert(site.to_string(), Instant::now());
    }

    fn get(&mut self, site: &str, url: &str, limit: u64) -> Result<(u16, String, Vec<u8>), Refusal> {
        self.wait(site);
        let mut resp = self.agent.get(url).call().map_err(|e| Refusal::Network(e.to_string()))?;
        let code = resp.status().as_u16();
        let kind = resp.headers().get("content-type").and_then(|v| v.to_str().ok()).unwrap_or("").to_lowercase();
        let mut body = Vec::new();
        if code == 200 {
            resp.body_mut().as_reader().take(limit + 1).read_to_end(&mut body).map_err(|e: io::Error| Refusal::Network(e.to_string()))?;
        }
        Ok((code, kind, body))
    }

    fn robots_for(&mut self, site: &str) -> &Robots {
        if !self.robots.contains_key(site) {
            let r = match self.get(site, &format!("{site}/robots.txt"), 512 << 10) {
                Ok((200, _, body)) => Robots::parse(&String::from_utf8_lossy(&body), AGENT_TOKEN),
                Ok((code, _, _)) if (400..500).contains(&code) => Robots::allow_all(),
                _ => Robots::deny_all(),
            };
            self.robots.insert(site.to_string(), r);
        }
        &self.robots[site]
    }
}

impl HttpFetcher {
    /// robots.txt, the per-site gap, then one GET accepting only the given content types.
    fn fetch_kind(&mut self, url: &str, kinds: &[&str], limit: u64) -> Result<Page, Refusal> {
        let (site, path) = split_url(url).ok_or(Refusal::BadUrl)?;
        if !self.robots_for(&site).allowed(&path) {
            return Err(Refusal::Robots);
        }
        let (code, kind, body) = self.get(&site, url, limit)?;
        if code != 200 {
            return Err(Refusal::Http(code));
        }
        if !kinds.iter().any(|k| kind.starts_with(k)) {
            return Err(Refusal::NotHtml(kind));
        }
        if body.len() as u64 > limit {
            return Err(Refusal::TooBig);
        }
        Ok(Page { url: url.to_string(), html: body })
    }
}

impl Fetcher for HttpFetcher {
    fn fetch(&mut self, url: &str) -> Result<Page, Refusal> {
        self.fetch_kind(url, &["text/html", "application/xhtml+xml"], MAX_BYTES)
    }

    fn fetch_json(&mut self, url: &str) -> Result<Page, Refusal> {
        self.fetch_kind(url, &["application/json"], MAX_JSON_BYTES)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_urls() {
        assert_eq!(split_url("https://Wiki.ArchLinux.org/title/Btrfs#Top"), Some(("https://wiki.archlinux.org".into(), "/title/Btrfs".into())));
        assert_eq!(split_url("https://example.org"), Some(("https://example.org".into(), "/".into())));
        assert_eq!(split_url("ftp://x/y"), None);
    }
}
