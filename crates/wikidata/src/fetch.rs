//! The only part of the import that uses the network: bounded queries to the Wikidata Query
//! Service, at most one every five seconds, with a clear User-Agent, timeouts, retries that
//! honour `Retry-After`, and a size limit. Every answer is cached as returned; a query already
//! in the cache is never sent again, so a stopped fetch resumes and the build works offline.

use std::collections::BTreeSet;
use fs_err::{self as fs, OpenOptions};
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
/// Tries after the first, and the waits between them: 15 s, 30 s, 1, 2, 4, 8, 10 and 10 minutes.
pub const RETRIES: u32 = 8;
pub const FIRST_WAIT: Duration = Duration::from_secs(15);
pub const LONGEST_WAIT: Duration = Duration::from_secs(600);
/// Most that a `Retry-After` is followed for.
const LONGEST_ASKED: Duration = Duration::from_secs(3600);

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

/// What one try to ask the service brought.
pub enum Try {
    Answer(String),
    /// Worth asking again: why, and how long the service said to wait.
    Again(String, Option<Duration>),
    /// The query itself ran out of time: worth asking again once, then it is too big.
    TooLong(String),
    Refused(String),
}

/// Asks until there is an answer: waits longer after each failure ([`FIRST_WAIT`], doubled up
/// to [`LONGEST_WAIT`]), or as long as the service says if that is more, and gives up after
/// [`RETRIES`] tries more. An overloaded service often answers 502 for a good while. A query that
/// runs out of time twice ends in an error of the kind `TimedOut`, so it can be asked in parts.
pub fn patiently(mut ask: impl FnMut() -> Try, mut sleep: impl FnMut(Duration)) -> io::Result<String> {
    let (mut wait, mut too_long) = (FIRST_WAIT, 0);
    for left in (0..=RETRIES).rev() {
        let (why, asked) = match ask() {
            Try::Answer(text) => return Ok(text),
            Try::Refused(why) => return Err(io::Error::other(why)),
            Try::Again(why, asked) => (why, asked),
            Try::TooLong(why) if too_long > 0 => return Err(io::Error::new(io::ErrorKind::TimedOut, why)),
            Try::TooLong(why) => {
                too_long += 1;
                (why, None)
            }
        };
        if left == 0 {
            return Err(io::Error::other(format!("{why}, after {} tries. Every answer so far is kept: run the same command again later to go on from here", RETRIES + 1)));
        }
        let pause = asked.unwrap_or_default().clamp(wait, LONGEST_ASKED);
        eprintln!("  {why}; waiting {}s ({left} tries left)", pause.as_secs());
        sleep(pause);
        wait = (wait * 2).min(LONGEST_WAIT);
    }
    unreachable!("the last try returns")
}

impl Wdqs {
    fn once(&mut self, q: &str) -> Try {
        self.wait(MIN_GAP);
        let mut resp = match self.agent.post(ENDPOINT).header("Accept", "text/tab-separated-values").send_form([("query", q)]) {
            Ok(r) => r,
            Err(e) => return Try::Again(format!("network error ({e})"), None),
        };
        let code = resp.status().as_u16();
        if matches!(code, 429 | 500 | 502 | 503 | 504) {
            let after = resp.headers().get("retry-after").and_then(|v| v.to_str().ok()?.parse().ok());
            return Try::Again(format!("HTTP {code}"), after.map(Duration::from_secs));
        }
        if code != 200 {
            return Try::Refused(format!("HTTP {code} from {ENDPOINT}"));
        }
        let mut body = String::new();
        match resp.body_mut().as_reader().take(MAX_BYTES + 1).read_to_string(&mut body) {
            Ok(n) if n as u64 > MAX_BYTES => Try::Refused(format!("an answer over {} MB", MAX_BYTES >> 20)),
            // A query that runs out of time midway ends its answer with a Java error, not a code.
            Ok(_) if body.contains("java.util.concurrent") => Try::TooLong("the service ran out of time".into()),
            Ok(_) if cut_off(&body) => Try::Again("answer cut off".into(), None),
            Ok(_) => Try::Answer(body),
            Err(e) => Try::Again(format!("answer cut off ({e})"), None),
        }
    }
}

/// The service sometimes stops an answer partway and still reports success: the last line has no
/// end, or the answer stops exactly where one of its 32 KB blocks does.
fn cut_off(body: &str) -> bool {
    !body.ends_with('\n') || body.len().is_multiple_of(32 << 10)
}

impl Endpoint for Wdqs {
    fn query(&mut self, q: &str) -> io::Result<String> {
        patiently(|| self.once(q), thread::sleep)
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

    /// The cached answer at `rel`, or the service's answer (then cached and logged). An answer that
    /// is there but can't be read is an error: it is never asked for again.
    pub fn get(&self, rel: &str, q: &str, ep: &mut dyn Endpoint) -> io::Result<(String, bool)> {
        let path = self.path(rel);
        match fs::read_to_string(&path) {
            Ok(text) => return Ok((text, false)),
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
        let text = ep.query(q)?;
        self.keep(rel, &text)?;
        Ok((text, true))
    }

    /// Caches `text` at `rel` and logs it.
    pub fn keep(&self, rel: &str, text: &str) -> io::Result<()> {
        let path = self.path(rel);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let tmp = path.with_extension("part");
        fs::write(&tmp, text)?;
        fs::rename(&tmp, &path)?;
        let rows = text.lines().count().saturating_sub(1);
        let mut log = OpenOptions::new().create(true).append(true).open(self.path("manifest.tsv"))?;
        writeln!(log, "{rel}\t{}\t{rows}\t{ENDPOINT}", today())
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn half_an_answer_is_no_answer() {
        assert!(cut_off("?item\n<http://www.wikidata.org/entity/Q1") && cut_off("") && cut_off(&"1234567\n".repeat(4096)));
        assert!(!cut_off("?item\n") && !cut_off("?item\n<http://www.wikidata.org/entity/Q1>\n"));
    }

    #[test]
    fn waits_longer_after_each_502_and_says_how_to_go_on() {
        let (mut asked, mut waits) = (0, Vec::new());
        let got = patiently(
            || {
                asked += 1;
                match asked {
                    1..=5 => Try::Again("HTTP 502".into(), None),
                    6 => Try::Again("HTTP 429".into(), Some(Duration::from_secs(900))),
                    7 => Try::Again("HTTP 503".into(), Some(Duration::from_secs(1))),
                    _ => Try::Answer("rows".into()),
                }
            },
            |d| waits.push(d.as_secs()),
        );
        assert_eq!(got.unwrap(), "rows");
        assert_eq!(waits, [15, 30, 60, 120, 240, 900, 600]);

        waits.clear();
        let err = patiently(|| Try::Again("HTTP 502".into(), None), |d| waits.push(d.as_secs())).unwrap_err().to_string();
        assert_eq!(waits, [15, 30, 60, 120, 240, 480, 600, 600]);
        assert!(err.contains("run the same command again"), "{err}");

        waits.clear();
        let err = patiently(|| Try::TooLong("out of time".into()), |d| waits.push(d.as_secs())).unwrap_err();
        assert_eq!((err.kind(), &waits[..]), (io::ErrorKind::TimedOut, &[15][..]));

        waits.clear();
        assert!(patiently(|| Try::Refused("HTTP 400".into()), |d| waits.push(d.as_secs())).is_err() && waits.is_empty());
    }
}
