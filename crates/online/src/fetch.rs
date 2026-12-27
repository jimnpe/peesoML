//! A polite page fetcher: robots.txt is read once per site and obeyed (one that couldn't be read
//! blocks the site only until it is asked for again a few minutes later); at most one request per
//! site every few seconds (longer if robots.txt asks); a clear User-Agent; connect and total
//! timeouts; a size limit (of a longer page only the start is read); HTML only; http(s) only;
//! few redirects. The page comes back as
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
/// Largest part of a page read (bytes): of a longer page, only its start is read.
pub const MAX_BYTES: u64 = 2 << 20;
/// A robots.txt that couldn't be read is asked for again after this long, not at the next start.
pub const ROBOTS_RETRY: Duration = Duration::from_secs(5 * 60);

/// A fetched HTML page (never written to disk by peesoML).
#[derive(Clone, Debug)]
pub struct Page {
    pub url: String,
    pub html: Vec<u8>,
}

/// What came of asking a site for its robots.txt.
enum Rules {
    Read(Robots),
    /// It couldn't be read (the network, or the site's own trouble): nothing may be read there
    /// until it is asked for again, after `ROBOTS_RETRY`.
    Unread(Instant, String),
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
    /// The site's robots.txt couldn't be read just now, so nothing there may be read yet.
    RobotsUnread(String),
    /// The site said "too many requests": nothing is asked of it for this long.
    Busy(Duration),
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
            Self::Busy(d) => write!(f, "too many requests, asked to wait {} s", d.as_secs()),
            Self::Network(e) => write!(f, "network error: {e}"),
            Self::RobotsUnread(e) => write!(f, "robots.txt could not be read ({e}); asked again in a few minutes"),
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
    robots: HashMap<String, Rules>,
    last: HashMap<String, Instant>,
    gap: Duration,
    /// Sites that said "too many requests", and until when they are left alone.
    busy: HashMap<String, Instant>,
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
        Self { agent: config.into(), robots: HashMap::new(), last: HashMap::new(), gap, busy: HashMap::new() }
    }

    fn wait(&mut self, site: &str) {
        let read = |r: &Rules| if let Rules::Read(r) = r { r.crawl_delay } else { None };
        let delay = self.robots.get(site).and_then(read).map_or(self.gap, |d| self.gap.max(Duration::from_secs_f32(d.min(60.0))));
        if let Some(last) = self.last.get(site)
            && last.elapsed() < delay
        {
            thread::sleep(delay - last.elapsed());
        }
        self.last.insert(site.to_string(), Instant::now());
    }

    fn get(&mut self, site: &str, url: &str, limit: u64) -> Result<(u16, String, Vec<u8>), Refusal> {
        // A site that asked us to wait gets no request at all until then.
        if let Some(until) = self.busy.get(site).copied() {
            match until.checked_duration_since(Instant::now()) {
                Some(left) if !left.is_zero() => return Err(Refusal::Busy(left)),
                _ => {
                    self.busy.remove(site);
                }
            }
        }
        self.wait(site);
        let mut resp = self.agent.get(url).call().map_err(|e| Refusal::Network(e.to_string()))?;
        let code = resp.status().as_u16();
        let after = resp.headers().get("retry-after").and_then(|v| v.to_str().ok()).map(str::to_string);
        if code == 429 || code == 503 && after.is_some() {
            let wait = retry_after(after.as_deref());
            self.busy.insert(site.to_string(), Instant::now() + wait);
            return Err(Refusal::Busy(wait));
        }
        let kind = resp.headers().get("content-type").and_then(|v| v.to_str().ok()).unwrap_or("").to_lowercase();
        let mut body = Vec::new();
        if code == 200 {
            resp.body_mut().as_reader().take(limit + 1).read_to_end(&mut body).map_err(|e: io::Error| Refusal::Network(e.to_string()))?;
        }
        Ok((code, kind, body))
    }

    /// The site's robots.txt, read once; one that couldn't be read is asked for again later.
    fn robots_for(&mut self, site: &str) -> Result<&Robots, Refusal> {
        let stale = match self.robots.get(site) {
            None => true,
            Some(Rules::Unread(when, _)) => when.elapsed() >= ROBOTS_RETRY,
            Some(Rules::Read(_)) => false,
        };
        if stale {
            let r = match self.get(site, &format!("{site}/robots.txt"), 512 << 10) {
                Ok((200, _, body)) => Rules::Read(Robots::parse(&String::from_utf8_lossy(&body), AGENT_TOKEN)),
                Ok((code, _, _)) if (400..500).contains(&code) => Rules::Read(Robots::allow_all()),
                Ok((code, _, _)) => Rules::Unread(Instant::now(), format!("HTTP {code}")),
                Err(e) => Rules::Unread(Instant::now(), e.to_string()),
            };
            self.robots.insert(site.to_string(), r);
        }
        match &self.robots[site] {
            Rules::Read(r) => Ok(r),
            Rules::Unread(_, why) => Err(Refusal::RobotsUnread(why.clone())),
        }
    }
}

impl HttpFetcher {
    /// robots.txt, the per-site gap, then one GET accepting only the given content types. `cut`:
    /// of a longer answer, keep the first `limit` bytes instead of refusing it.
    fn fetch_kind(&mut self, url: &str, kinds: &[&str], limit: u64, cut: bool) -> Result<Page, Refusal> {
        let (site, path) = split_url(url).ok_or(Refusal::BadUrl)?;
        if !self.robots_for(&site)?.allowed(&path) {
            return Err(Refusal::Robots);
        }
        let (code, kind, mut body) = self.get(&site, url, limit)?;
        if code != 200 {
            return Err(Refusal::Http(code));
        }
        if !kinds.iter().any(|k| kind.starts_with(k)) {
            return Err(Refusal::NotHtml(kind));
        }
        if body.len() as u64 > limit {
            if !cut {
                return Err(Refusal::TooBig);
            }
            body.truncate(limit as usize);
        }
        Ok(Page { url: url.to_string(), html: body })
    }
}

impl Fetcher for HttpFetcher {
    fn fetch(&mut self, url: &str) -> Result<Page, Refusal> {
        self.fetch_kind(url, &["text/html", "application/xhtml+xml"], MAX_BYTES, true)
    }

    fn fetch_json(&mut self, url: &str) -> Result<Page, Refusal> {
        self.fetch_kind(url, &["application/json", "application/sparql-results+json"], MAX_JSON_BYTES, false)
    }
}

/// How long a "too many requests" asks to wait: its `Retry-After` in seconds, at most an hour;
/// a minute when it gives none, or gives a date.
pub fn retry_after(header: Option<&str>) -> Duration {
    let secs = header.and_then(|h| h.trim().parse::<u64>().ok()).unwrap_or(BUSY_WAIT);
    Duration::from_secs(secs.clamp(1, 3600))
}

/// The wait after a "too many requests" that names none.
const BUSY_WAIT: u64 = 60;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn waits_as_asked() {
        assert_eq!(retry_after(Some("120")), Duration::from_secs(120));
        assert_eq!(retry_after(None), Duration::from_secs(60));
        assert_eq!(retry_after(Some("Wed, 21 Oct 2026 07:28:00 GMT")), Duration::from_secs(60));
        assert_eq!(retry_after(Some("99999")), Duration::from_secs(3600));
    }

    #[test]
    fn splits_urls() {
        assert_eq!(split_url("https://Wiki.ArchLinux.org/title/Btrfs#Top"), Some(("https://wiki.archlinux.org".into(), "/title/Btrfs".into())));
        assert_eq!(split_url("https://example.org"), Some(("https://example.org".into(), "/".into())));
        assert_eq!(split_url("ftp://x/y"), None);
    }
}
