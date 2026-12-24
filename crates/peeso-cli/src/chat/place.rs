//! What `chat` waits for: the next line typed, and the country found from the IP address
//! (`online::country`), which runs beside the chat so that no reply waits for it.
//!
//! - In a crisis with no country set, it is looked up at that moment (`now`).
//! - `--locate` also looks it up when a chat starts, at most once a day, and keeps the code in
//!   `<personal>.country` (`daily`).
//! - Every lookup is logged in `<personal>.audit.log`: time (UTC) and country, never the address
//!   and never the reason.

use std::fs::OpenOptions;
use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use online::country;
use online::fetch::HttpFetcher;
use understand::calendar::{Date, Moment};
use understand::store::{beside, read, write};

/// Once the input has ended, how long a running lookup may still take to correct a reply.
const LAST_WORD: Duration = Duration::from_secs(10);

pub enum Event {
    Line(io::Result<String>),
    /// `None`: it could not be found out.
    Country(Option<String>),
}

enum Sent {
    Event(Event),
    End,
}

pub struct Lookup {
    personal: PathBuf,
    tell: Sender<Sent>,
    hear: Receiver<Sent>,
    running: bool,
    ended: bool,
}

fn today() -> String {
    Moment::now().date.to_string()
}

fn time_utc() -> String {
    let s = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let t = s % 86_400;
    format!("{}T{:02}:{:02}:{:02}Z", Date::from_days((s / 86_400) as i64), t / 3600, t / 60 % 60, t % 60)
}

fn log(personal: &Path, code: Option<&str>) -> io::Result<()> {
    let mut f = OpenOptions::new().create(true).append(true).open(beside(personal, ".audit.log"))?;
    writeln!(f, "{}\tcountry-lookup\t{}", time_utc(), code.unwrap_or("not found"))
}

/// Today's answer, if there is one. An older one may be from before a journey.
fn kept(personal: &Path) -> Option<String> {
    let rows = read(&beside(personal, ".country")).ok()?;
    let row = rows.first()?;
    (row.len() == 2 && row[0] == today()).then(|| row[1].clone())
}

impl Lookup {
    pub fn new(personal: &Path) -> Self {
        let (tell, hear) = channel();
        Self { personal: personal.to_path_buf(), tell, hear, running: false, ended: false }
    }

    /// Passes on what is typed.
    pub fn read_lines(&self) {
        let tell = self.tell.clone();
        thread::spawn(move || {
            for line in io::stdin().lock().lines() {
                if tell.send(Sent::Event(Event::Line(line))).is_err() {
                    return;
                }
            }
            let _ = tell.send(Sent::End);
        });
    }

    pub fn daily(&mut self) {
        match kept(&self.personal) {
            Some(code) => {
                let _ = self.tell.send(Sent::Event(Event::Country(Some(code))));
            }
            None => {
                eprintln!("(looking up which country you are in: {} sees your IP address)", country::service());
                self.start(true);
            }
        }
    }

    /// One at a time: a lookup already under way answers this one too.
    pub fn now(&mut self) {
        self.start(false);
    }

    fn start(&mut self, keep: bool) {
        if std::mem::replace(&mut self.running, true) {
            return;
        }
        let (tell, personal) = (self.tell.clone(), self.personal.clone());
        thread::spawn(move || {
            let code = country::look_up(&mut HttpFetcher::for_country());
            // A log or a file that can't be written must not keep the helpline back.
            if let Err(e) = log(&personal, code.as_deref()) {
                eprintln!("(could not log the country lookup: {e})");
            }
            if let Some(c) = code.as_ref().filter(|_| keep) {
                let _ = write(&beside(&personal, ".country"), "date, country code found from the IP address (chat --locate)", std::iter::once(vec![today(), c.clone()]));
            }
            let _ = tell.send(Sent::Event(Event::Country(code)));
        });
    }

    /// What a lookup found, waiting at most `wait` for it: `Some(None)` when it found nothing.
    pub fn found(&mut self, wait: Duration) -> Option<Option<String>> {
        match self.hear.recv_timeout(wait).ok()? {
            Sent::Event(Event::Country(code)) => {
                self.running = false;
                Some(code)
            }
            _ => None,
        }
    }

    /// The next thing that happens; `None` when the input has ended and nothing is under way.
    pub fn next(&mut self) -> Option<Event> {
        loop {
            let sent = match (self.ended, self.running) {
                (true, false) => return None,
                (true, true) => self.hear.recv_timeout(LAST_WORD).ok()?,
                _ => self.hear.recv().ok()?,
            };
            match sent {
                Sent::End => self.ended = true,
                Sent::Event(e) => {
                    self.running &= !matches!(e, Event::Country(_));
                    return Some(e);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_kept_country_lasts_a_day() {
        let p = std::env::temp_dir().join(format!("peeso_place_{}.hdc", std::process::id()));
        let file = beside(&p, ".country");
        std::fs::write(&file, format!("# x\n{}\tIE\n", today())).unwrap();
        assert_eq!(kept(&p).as_deref(), Some("IE"));
        std::fs::write(&file, "# x\n2020-01-01\tIE\n").unwrap();
        assert_eq!(kept(&p), None);
        std::fs::remove_file(file).unwrap();
        assert_eq!(kept(&p), None);
    }
}
