//! Accounts and devices. peesoML is for adults only: the first-time setup and every account
//! need an 18+ confirmation against the adults-only clause (`data/terms/adults-only.txt`),
//! made by the person (self) or, for a household account, by an admin. There are no age
//! bands and no accounts for minors. Each account opts in to profanity and adult-factual
//! content separately; both are off by default. A shared device (a speaker in a common room)
//! stays at general whatever the account allows, unless the admin changes that device.
//!
//! Every confirmation and level change is appended to the audit trail
//! (`<store>.audit.log`: UTC time, action, account or device, detail; never anything else).

use fs_err::{self as fs, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::levels::{Allowance, Level};

/// An 18+ confirmation: when, against which clause, and who confirmed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Confirmation {
    pub time: String,
    /// SHA-256 of the clause text that was shown.
    pub clause: String,
    /// "self", or the confirming admin's account name.
    pub by: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Account {
    pub name: String,
    #[serde(default)]
    pub admin: bool,
    pub adult: Confirmation,
    #[serde(default)]
    pub allow: Allowance,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Device {
    pub name: String,
    /// In a common room: general only, unless the admin allows more here.
    pub shared: bool,
    #[serde(default)]
    pub allow: Allowance,
    pub adult: Confirmation,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Store {
    /// The first-time setup's adults-only tick.
    #[serde(default)]
    pub setup: Option<Confirmation>,
    #[serde(default)]
    pub accounts: Vec<Account>,
    #[serde(default)]
    pub devices: Vec<Device>,
    /// API keys, hashed (`keys`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub keys: Vec<crate::keys::ApiKey>,
    #[serde(skip)]
    path: PathBuf,
}

pub(crate) fn err(msg: String) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, msg)
}

/// Current UTC time as `YYYY-MM-DDTHH:MM:SSZ`.
pub fn now() -> String {
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs()) as i64;
    let (days, rest) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z", rest / 3600, rest % 3600 / 60, rest % 60)
}

impl Store {
    /// Opens the store at `path` (empty if the file doesn't exist yet).
    pub fn open(path: &Path) -> io::Result<Self> {
        let mut s: Store = match fs::read_to_string(path) {
            Ok(t) => serde_json::from_str(&t).map_err(io::Error::other)?,
            Err(e) if e.kind() == io::ErrorKind::NotFound => Store::default(),
            Err(e) => return Err(e),
        };
        s.path = path.to_path_buf();
        Ok(s)
    }

    pub(crate) fn save(&self) -> io::Result<()> {
        let tmp = self.path.with_extension("tmp");
        fs::write(&tmp, serde_json::to_string_pretty(self).map_err(io::Error::other)?)?;
        fs::rename(tmp, &self.path)
    }

    pub fn audit_path(&self) -> PathBuf {
        PathBuf::from(format!("{}.audit.log", self.path.display()))
    }

    pub(crate) fn audit(&self, time: &str, action: &str, who: &str, detail: &str) -> io::Result<()> {
        let mut f = OpenOptions::new().create(true).append(true).open(self.audit_path())?;
        writeln!(f, "{time}\t{action}\t{who}\t{detail}")
    }

    /// The first-time setup: `ticked` must be true (the box is never pre-ticked).
    pub fn accept_setup(&mut self, ticked: bool, clause_sha: &str) -> io::Result<()> {
        if !ticked {
            return Err(err("setup can't continue until the adults-only box is ticked".into()));
        }
        let _leave = maintenance::writing()?;
        let c = Confirmation { time: now(), clause: clause_sha.into(), by: "self".into() };
        self.audit(&c.time, "setup adults-only confirmed", "-", &format!("clause {clause_sha}"))?;
        self.setup = Some(c);
        self.save()
    }

    pub fn account(&self, name: &str) -> Option<&Account> {
        self.accounts.iter().find(|a| a.name == name)
    }

    /// Creates an account. `confirmed_by` is None when the person confirms they are 18+
    /// themselves (`ticked`), or the admin who confirms it for a household account.
    pub fn create_account(&mut self, name: &str, ticked: bool, confirmed_by: Option<&str>, admin: bool, clause_sha: &str) -> io::Result<()> {
        if self.setup.is_none() {
            return Err(err("finish the first-time setup (adults-only confirmation) first".into()));
        }
        if self.account(name).is_some() {
            return Err(err(format!("account {name} already exists")));
        }
        let by = match confirmed_by {
            Some(a) if self.account(a).is_some_and(|x| x.admin) => a.to_string(),
            Some(a) => return Err(err(format!("{a} is not an admin account"))),
            None if ticked => "self".to_string(),
            None => return Err(err("the account can't be created until its 18+ confirmation is ticked".into())),
        };
        let _leave = maintenance::writing()?;
        // The first account administers the household.
        let admin = admin || self.accounts.is_empty();
        let c = Confirmation { time: now(), clause: clause_sha.into(), by: by.clone() };
        self.audit(&c.time, "account adults-only confirmed", name, &format!("clause {clause_sha}; by {by}"))?;
        self.accounts.push(Account { name: name.into(), admin, adult: c, allow: Allowance::default() });
        self.save()
    }

    /// Switches profanity or adult-factual on or off for an account.
    pub fn set_account_level(&mut self, name: &str, level: Level, on: bool) -> io::Result<()> {
        let _leave = maintenance::writing()?;
        let a = self.accounts.iter_mut().find(|a| a.name == name).ok_or_else(|| err(format!("no account {name}")))?;
        set(&mut a.allow, level, on)?;
        self.audit(&now(), "account content level", name, &format!("{} {}", level.name(), if on { "on" } else { "off" }))?;
        self.save()
    }

    /// Adds a device; setting it up is itself an 18+ confirmation (the short clause).
    pub fn add_device(&mut self, name: &str, shared: bool, ticked: bool, clause_sha: &str) -> io::Result<()> {
        if !ticked {
            return Err(err("the device can't be set up until its adults-only confirmation is ticked".into()));
        }
        if self.devices.iter().any(|d| d.name == name) {
            return Err(err(format!("device {name} already exists")));
        }
        let _leave = maintenance::writing()?;
        let c = Confirmation { time: now(), clause: clause_sha.into(), by: "self".into() };
        self.audit(&c.time, "device adults-only confirmed", name, &format!("clause {clause_sha}; {}", if shared { "shared" } else { "personal" }))?;
        self.devices.push(Device { name: name.into(), shared, allow: Allowance::default(), adult: c });
        self.save()
    }

    /// The admin changes what a device allows.
    pub fn set_device_level(&mut self, device: &str, admin: &str, level: Level, on: bool) -> io::Result<()> {
        if !self.account(admin).is_some_and(|a| a.admin) {
            return Err(err(format!("{admin} is not an admin account")));
        }
        let _leave = maintenance::writing()?;
        let d = self.devices.iter_mut().find(|d| d.name == device).ok_or_else(|| err(format!("no device {device}")))?;
        set(&mut d.allow, level, on)?;
        self.audit(&now(), "device content level", device, &format!("{} {} by {admin}", level.name(), if on { "on" } else { "off" }))?;
        self.save()
    }

    /// What `account` may see on `device`: nothing beyond general without an account; a
    /// shared device limits it to what the admin allowed there.
    pub fn allowance(&self, account: Option<&str>, device: Option<&str>) -> Allowance {
        let a = account.and_then(|n| self.account(n)).map_or(Allowance::default(), |a| a.allow);
        match device.and_then(|n| self.devices.iter().find(|d| d.name == n)) {
            Some(d) if d.shared => a.and(d.allow),
            _ => a,
        }
    }
}

fn set(a: &mut Allowance, level: Level, on: bool) -> io::Result<()> {
    match level {
        Level::Profanity => a.profanity = on,
        Level::AdultFactual => a.adult_factual = on,
        _ => return Err(err(format!("{} is not an opt-in level (only profanity and adult-factual are)", level.name()))),
    }
    Ok(())
}
