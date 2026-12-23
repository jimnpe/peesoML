//! `chat --locate`: finds the country from the IP address (`online::country`), so a crisis reply
//! has the right number. It runs beside the chat when a session starts, at most once a day, and
//! never because of anything that was said. No reply waits for it: until it answers, or with the
//! network off, the time zone decides. The country code is kept in `<personal>.country`.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, channel};
use std::thread;

use online::fetch::{Fetcher, HttpFetcher};
use understand::calendar::Moment;
use understand::store::{beside, read, write};

pub struct Lookup(Receiver<String>);

fn today() -> String {
    Moment::now().date.to_string()
}

/// Today's answer, if there is one. An older one may be from before a journey.
fn kept(path: &Path) -> Option<String> {
    let rows = read(path).ok()?;
    let row = rows.first()?;
    (row.len() == 2 && row[0] == today()).then(|| row[1].clone())
}

impl Lookup {
    pub fn start(personal: &Path, look_up: fn(&mut dyn Fetcher) -> Option<String>) -> Self {
        let (tell, hear) = channel();
        let path: PathBuf = beside(personal, ".country");
        if let Some(code) = kept(&path) {
            let _ = tell.send(code);
            return Self(hear);
        }
        eprintln!("(looking up which country you are in: {} sees your IP address)", online::country::SERVICE);
        thread::spawn(move || {
            if let Some(code) = look_up(&mut HttpFetcher::new()) {
                // Not being able to keep it only means asking again next time.
                let _ = write(&path, "date, country code found from the IP address (chat --locate)", std::iter::once(vec![today(), code.clone()]));
                let _ = tell.send(code);
            }
        });
        Self(hear)
    }

    /// The country, once it is known.
    pub fn take(&mut self) -> Option<String> {
        self.0.try_recv().ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn personal(name: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("peeso_place_{name}_{}.hdc", std::process::id()));
        let _ = std::fs::remove_file(beside(&p, ".country"));
        p
    }

    #[test]
    fn asks_once_a_day() {
        let p = personal("once");
        let first = Lookup::start(&p, |_| Some("IE".into()));
        assert_eq!(first.0.recv().unwrap(), "IE");
        let mut again = Lookup::start(&p, |_| panic!("asked twice"));
        assert_eq!(again.take().as_deref(), Some("IE"));
        std::fs::write(beside(&p, ".country"), "2020-01-01\tIE\n").unwrap();
        assert_eq!(Lookup::start(&p, |_| Some("NZ".into())).0.recv().unwrap(), "NZ");
        std::fs::remove_file(beside(&p, ".country")).unwrap();
    }

    #[test]
    fn no_network_is_no_answer_and_nothing_is_kept() {
        let p = personal("off");
        assert!(Lookup::start(&p, |_| None).0.recv().is_err());
        assert!(!beside(&p, ".country").exists());
    }
}
