//! Reading online, as a bonus: peesoML works exactly the same with the network off. A polite
//! fetcher (`fetch`, `robots`), main-text extraction behind our own interface (`extract`),
//! fact extraction v1 by fixed pattern rules (`patterns`) mapped to concepts with the existing
//! matcher (`concepts`, with WordNet word classes from `words`), and a quarantine overlay for what was read (`store`). Page text is
//! never stored: only facts, each with its URL, page title, site, date fetched and licence.

pub mod concepts;
pub mod country;
pub mod dated;
pub mod disambig;
pub mod extract;
pub mod fetch;
pub mod infobox;
pub mod lead;
pub mod markup;
pub mod notes;
pub mod patterns;
pub mod population;
pub mod read;
pub mod robots;
pub mod search;
pub mod sites;
pub mod store;
pub mod words;

use std::time::{SystemTime, UNIX_EPOCH};

/// Today as `YYYY-MM-DD` (UTC).
pub fn today() -> String {
    let days = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() / 86_400) as i64;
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
