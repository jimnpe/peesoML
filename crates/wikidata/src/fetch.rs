//! The only part of the import that uses the network: bounded queries to the Wikidata Query
//! Service, at most one every five seconds, with a clear User-Agent, timeouts, retries that
//! honour `Retry-After`, and a size limit. Every answer is cached as returned; a query already
//! in the cache is never sent again, so a stopped fetch resumes and the build works offline.

use std::collections::BTreeSet;
use std::fs::{self, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::sparql::{self, BATCH, LABELS_DIR, SITELINKS_DIR, STATEMENTS_DIR};
use crate::{Root, is_qid_list};

pub const ENDPOINT: &str = "https://query.wikidata.org/sparql";
/// No contact address unless the user gives one (`--contact`): nothing personal is sent.
pub const USER_AGENT: &str = "peesoML-wikidata-import/0.1 (offline knowledge build; one query every 5 s; https://www.wikidata.org/wiki/Wikidata:Data_access)";
const MIN_GAP: Duration = Duration::from_secs(5);
const MAX_BYTES: u64 = 64 << 20;
const RETRIES: u32 = 4;

/// Something that answers SPARQL with TSV (the live service, or a fake in tests).
pub trait Endpoint {
    fn query(&mut self, sparql: &str) -> io::Result<String>;
}

pub struct Wdqs {
    agent: ureq::Agent,
    last: Option<Instant>,
}

impl Wdqs {
    pub fn new(contact: Option<&str>) -> Self {
        let ua = match contact {
            Some(c) => format!("{USER_AGENT} contact: {c}"),
            None => USER_AGENT.to_string(),
        };
        let config = ureq::Agent::config_builder()
            .user_agent(ua)
            .timeout_global(Some(Duration::from_secs(90)))
            .http_status_as_error(false)
            .build();
        Self { agent: config.into(), last: None }
    }

    fn wait(&mut self, gap: Duration) {
        if let Some(last) = self.last
            && last.elapsed() < gap
        {
            thread::sleep(gap - last.elapsed());
        }
        self.last = Some(Instant::now());
    }
}

impl Endpoint for Wdqs {
    fn query(&mut self, q: &str) -> io::Result<String> {
        let mut backoff = Duration::from_secs(10);
        for attempt in 0..=RETRIES {
            self.wait(MIN_GAP);
            let resp = self.agent.post(ENDPOINT).header("Accept", "text/tab-separated-values").send_form([("query", q)]);
            let mut resp = match resp {
                Ok(r) => r,
                Err(e) if attempt < RETRIES => {
                    eprintln!("  network error ({e}); retrying in {}s", backoff.as_secs());
                    thread::sleep(backoff);
                    backoff *= 2;
                    continue;
                }
                Err(e) => return Err(io::Error::other(e.to_string())),
            };
            let code = resp.status().as_u16();
            if code == 200 {
                let mut body = String::new();
                match resp.body_mut().as_reader().take(MAX_BYTES).read_to_string(&mut body) {
                    Ok(_) => return Ok(body),
                    Err(e) if attempt < RETRIES => {
                        eprintln!("  answer cut off ({e}); retrying in {}s", backoff.as_secs());
                        thread::sleep(backoff);
                        backoff *= 2;
                        continue;
                    }
                    Err(e) => return Err(e),
                }
            }
            if matches!(code, 429 | 500 | 502 | 503 | 504) && attempt < RETRIES {
                let after = resp.headers().get("retry-after").and_then(|v| v.to_str().ok()?.parse::<u64>().ok());
                let pause = after.map_or(backoff, Duration::from_secs);
                eprintln!("  HTTP {code}; waiting {}s", pause.as_secs());
                thread::sleep(pause);
                backoff *= 2;
                continue;
            }
            return Err(io::Error::other(format!("HTTP {code} from {ENDPOINT}")));
        }
        Err(io::Error::other("retries exhausted"))
    }
}

/// Today as `YYYY-MM-DD` (UTC).
pub fn today() -> String {
    let days = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() / 86_400) as i64;
    // Civil-from-days (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}")
}

pub struct Cache {
    pub dir: PathBuf,
}

impl Cache {
    pub fn new(dir: &Path) -> Self {
        Self { dir: dir.to_path_buf() }
    }

    pub fn path(&self, rel: &str) -> PathBuf {
        self.dir.join(rel)
    }

    /// The cached answer at `rel`, or the service's answer (then cached and logged).
    pub fn get(&self, rel: &str, q: &str, ep: &mut dyn Endpoint) -> io::Result<(String, bool)> {
        let path = self.path(rel);
        if let Ok(text) = fs::read_to_string(&path) {
            return Ok((text, false));
        }
        let text = ep.query(q)?;
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let tmp = path.with_extension("part");
        fs::write(&tmp, &text)?;
        fs::rename(&tmp, &path)?;
        let rows = text.lines().count().saturating_sub(1);
        let mut log = OpenOptions::new().create(true).append(true).open(self.path("manifest.tsv"))?;
        writeln!(log, "{rel}\t{}\t{rows}\t{ENDPOINT}", today())?;
        Ok((text, true))
    }
}

#[derive(Debug, Default)]
pub struct FetchStats {
    pub items: usize,
    pub queries_sent: usize,
    pub queries_cached: usize,
    pub excluded: usize,
}

/// Checks each root's label, lists members, then fetches statements and labels in batches.
pub fn fetch(roots: &[Root], cache: &Cache, ep: &mut dyn Endpoint) -> io::Result<FetchStats> {
    let mut st = FetchStats::default();
    let count = |sent: bool, st: &mut FetchStats| if sent { st.queries_sent += 1 } else { st.queries_cached += 1 };
    let mut items = BTreeSet::new();
    for r in roots {
        let (text, sent) = cache.get(&format!("roots/{}.tsv", r.qid), &sparql::root_check(&r.qid), ep)?;
        count(sent, &mut st);
        let label = sparql::rows(&text).first().and_then(|row| row.first().cloned()).unwrap_or_default();
        if !label.eq_ignore_ascii_case(&r.label) {
            return Err(io::Error::other(format!("{} is labelled {label:?} on Wikidata, not {:?}: fix roots.tsv", r.qid, r.label)));
        }
        let min = if r.exclude { 0 } else { r.min_sitelinks };
        let (text, sent) = cache.get(&format!("members/{}.tsv", r.qid), &sparql::members(&r.qid, min), ep)?;
        count(sent, &mut st);
        let found = sparql::rows(&text).into_iter().filter_map(|row| row.into_iter().next());
        if r.exclude {
            st.excluded += found.count();
        } else {
            items.extend(found.filter(|q| sparql::is_qid(q)));
        }
        eprintln!("{} ({}): {} items so far", r.qid, r.label, items.len());
    }
    let items: Vec<String> = items.into_iter().collect();
    // The item list is cached too, so batches always line up with their cached answers.
    let list = cache.path("items.txt");
    let items = match fs::read_to_string(&list) {
        Ok(t) if is_qid_list(&t) => t.lines().map(str::to_string).collect(),
        _ => {
            fs::create_dir_all(&cache.dir)?;
            fs::write(&list, items.join("\n"))?;
            items
        }
    };
    st.items = items.len();
    for (n, chunk) in items.chunks(BATCH).enumerate() {
        let (_, a) = cache.get(&format!("{STATEMENTS_DIR}/{n:05}.tsv"), &sparql::statements(chunk), ep)?;
        let (_, b) = cache.get(&format!("{LABELS_DIR}/{n:05}.tsv"), &sparql::labels(chunk), ep)?;
        let (_, c) = cache.get(&format!("{SITELINKS_DIR}/{n:05}.tsv"), &sparql::sitelinks(chunk), ep)?;
        count(a, &mut st);
        count(b, &mut st);
        count(c, &mut st);
        if a || b || c {
            eprintln!("  batch {}/{}", n + 1, items.len().div_ceil(BATCH));
        }
    }
    Ok(st)
}
