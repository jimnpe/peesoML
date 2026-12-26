//! The state folder: the locks `lock` and `door`, the pause in `pause`, and `log`. Writers go through the
//! door to share the lock; `flush` shuts the door first, so new writers can't keep it waiting.

use std::fs::{self, DirBuilder, File, OpenOptions, TryLockError};
use std::hash::{BuildHasher, RandomState};
use std::io::{self, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::{Paused, Writing, sync};

/// How long `flush` waits for a write under way. One takes milliseconds.
const PATIENCE: Duration = Duration::from_secs(30);

/// How a pause ended before `resume`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ended {
    RanOut,
    /// Something had to be deleted at once.
    Early,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pause {
    pub id: String,
    /// Milliseconds since 1970.
    pub since: u128,
    pub until: u128,
    pub ended: Option<Ended>,
}

/// What `resume` found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Nothing was written from `flush` until now.
    Held(Pause),
    Over(Pause, Ended),
    /// The pause there is, is another one.
    Other(Pause),
    None,
}

#[derive(Clone, Debug)]
pub struct State {
    pub(crate) dir: PathBuf,
}

fn millis() -> u128 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis())
}

/// `YYYY-MM-DDTHH:MM:SSZ`.
pub fn time(ms: u128) -> String {
    let secs = (ms / 1000) as i64;
    let (days, s) = (secs / 86_400, secs % 86_400);
    // Days to a date, after Howard Hinnant's `civil_from_days`.
    let z = days + 719_468;
    let (era, doe) = (z / 146_097, z % 146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{:02}T{:02}:{:02}:{:02}Z", doy - (153 * mp + 2) / 5 + 1, s / 3600, s / 60 % 60, s % 60)
}

impl Pause {
    fn read(text: &str) -> Option<Self> {
        let get = |k: &str| text.lines().find_map(|l| l.strip_prefix(k)?.strip_prefix('='));
        let ended = match get("ended")? {
            "ran-out" => Some(Ended::RanOut),
            "early" => Some(Ended::Early),
            _ => None,
        };
        Some(Self { id: get("id")?.into(), since: get("since")?.parse().ok()?, until: get("until")?.parse().ok()?, ended })
    }

    fn text(&self) -> String {
        let ended = match self.ended {
            Some(Ended::RanOut) => "ran-out",
            Some(Ended::Early) => "early",
            None => "no",
        };
        format!("id={}\nsince={}\nuntil={}\nended={ended}\n", self.id, self.since, self.until)
    }

    /// How it ended by `now`, if it did.
    fn over(&self, now: u128) -> Option<Ended> {
        self.ended.or_else(|| (now >= self.until || now < self.since).then_some(Ended::RanOut))
    }

    /// When it ends by itself, in UTC.
    pub fn end(&self) -> String {
        time(self.until)
    }
}

impl State {
    pub fn new(dir: PathBuf) -> Self {
        Self { dir }
    }

    fn file(&self, name: &str) -> PathBuf {
        self.dir.join(name)
    }

    /// Makes the folder and `lock`: from now on writers can be paused.
    pub fn make(&self) -> io::Result<()> {
        DirBuilder::new().recursive(true).mode(0o700).create(&self.dir)?;
        // `lock` last: writers look for that one.
        ["door", "lock"].iter().try_for_each(|n| OpenOptions::new().create(true).append(true).open(self.file(n)).map(|_| ()))
    }

    pub fn pause(&self) -> io::Result<Option<Pause>> {
        match fs::read_to_string(self.file("pause")) {
            Ok(t) => Ok(Pause::read(&t)),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// The pause that holds at this moment.
    pub fn active(&self) -> Option<Pause> {
        self.pause().ok().flatten().filter(|p| p.over(millis()).is_none())
    }

    pub(crate) fn writing(&self) -> io::Result<Writing> {
        let lock = match File::open(self.file("lock")) {
            Ok(f) => f,
            // Nothing was ever paused here.
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Writing::new(None)),
            Err(e) => return Err(e),
        };
        let door = File::open(self.file("door"))?;
        door.lock_shared()?;
        lock.lock_shared()?;
        drop(door);
        if self.pause()?.is_some_and(|p| p.over(millis()).is_none()) {
            return Err(Paused.into());
        }
        Ok(Writing::new(Some(lock)))
    }

    /// No write is under way while these are held.
    fn alone(&self) -> io::Result<[File; 2]> {
        let start = Instant::now();
        let shut = |name| {
            let lock = File::open(self.file(name))?;
            loop {
                match lock.try_lock() {
                    Ok(()) => return Ok(lock),
                    Err(TryLockError::WouldBlock) if start.elapsed() < PATIENCE => thread::sleep(Duration::from_millis(1)),
                    Err(TryLockError::WouldBlock) => return Err(io::Error::new(io::ErrorKind::TimedOut, "something has been writing for 30 seconds")),
                    Err(TryLockError::Error(e)) => return Err(e),
                }
            }
        };
        Ok([shut("door")?, shut("lock")?])
    }

    fn put(&self, p: &Pause) -> io::Result<()> {
        let tmp = self.file("pause.tmp");
        let mut f = OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&tmp)?;
        f.write_all(p.text().as_bytes())?;
        f.sync_all()?;
        fs::rename(tmp, self.file("pause"))?;
        File::open(&self.dir)?.sync_all()
    }

    fn log(&self, what: &str, detail: &str) -> io::Result<()> {
        let mut f = OpenOptions::new().create(true).append(true).open(self.file("log"))?;
        writeln!(f, "{}\t{what}\t{detail}", time(millis()))
    }

    /// Starts a pause of `length` and brings `roots` to disk. An error when one is already on.
    pub fn flush(&self, length: Duration, roots: &[PathBuf]) -> io::Result<Pause> {
        self.make()?;
        let pause = {
            let _alone = self.alone()?;
            self.note_over()?;
            if let Some(p) = self.active() {
                return Err(io::Error::other(format!("already paused for another backup ({}), until {} at the latest", p.id, p.end())));
            }
            let now = millis();
            let id = format!("{:08x}", RandomState::new().hash_one(now) as u32);
            let pause = Pause { id, since: now, until: now + length.as_millis(), ended: None };
            self.put(&pause)?;
            pause
        };
        // From here on nobody writes, so what is synced stays as it is.
        if let Err(e) = roots.iter().try_for_each(|r| sync::tree(r)) {
            let _ = fs::remove_file(self.file("pause"));
            let _ = self.log("flush-failed", &pause.id);
            return Err(e);
        }
        self.log("paused", &format!("{}\tuntil {}", pause.id, pause.end()))?;
        Ok(pause)
    }

    /// Ends the pause; `id` says which one is meant.
    pub fn resume(&self, id: Option<&str>) -> io::Result<Outcome> {
        if self.pause()?.is_none() {
            return Ok(Outcome::None);
        }
        let _alone = self.alone()?;
        self.note_over()?;
        let Some(p) = self.pause()? else { return Ok(Outcome::None) };
        if id.is_some_and(|id| id != p.id) {
            return Ok(Outcome::Other(p));
        }
        let ended = p.over(millis());
        fs::remove_file(self.file("pause"))?;
        self.log(if ended.is_none() { "resumed" } else { "resumed-too-late" }, &p.id)?;
        Ok(match ended {
            Some(how) => Outcome::Over(p, how),
            None => Outcome::Held(p),
        })
    }

    /// Under the exclusive lock: writes down that a pause ran out, once.
    fn note_over(&self) -> io::Result<()> {
        match self.pause()? {
            Some(p) if p.ended.is_none() && p.over(millis()).is_some() => {
                self.put(&Pause { ended: Some(Ended::RanOut), ..p.clone() })?;
                self.log("ran-out", &format!("{}\twrites go on; a copy made meanwhile may be bad", p.id))
            }
            _ => Ok(()),
        }
    }

    pub(crate) fn tick(&self) -> io::Result<()> {
        match self.pause()? {
            Some(p) if p.ended.is_none() && p.over(millis()).is_some() => {
                let _alone = self.alone()?;
                self.note_over()
            }
            _ => Ok(()),
        }
    }

    pub(crate) fn end_early(&self) -> io::Result<()> {
        if self.active().is_none() {
            return Ok(());
        }
        let _alone = self.alone()?;
        let Some(p) = self.active() else { return Ok(()) };
        self.put(&Pause { ended: Some(Ended::Early), ..p.clone() })?;
        self.log("ended-early", &format!("{}\tsomething had to be deleted at once; a copy made meanwhile may be bad", p.id))
    }

    pub fn log_path(&self) -> PathBuf {
        self.file("log")
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }
}
