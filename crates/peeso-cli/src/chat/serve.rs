//! `peeso-cli serve --api`: the OpenAI-compatible API (crate `api`), answered through the same
//! steps as `chat`.
//!
//! - Every account has an answerer of its own over its own files (`<users>/<account>/`), so
//!   nothing personal is shared between two accounts, pages read online included.
//! - A chat app sends the whole conversation with each message. No chat is stored here: an
//!   account's current conversation is known by the fingerprints of its messages. A request
//!   that goes on with it does; any other starts a new one.
//! - The accounts file is read for every request, so a revoked key or a changed content level
//!   counts at once.

use std::collections::HashMap;
use std::io;
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process;
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};

use api::{Answer, Asked, Peeso, Who};
use content::accounts::{Store, now};

use super::cite::Cite;
use super::opts::{Opts, flags};
use super::person::Person;

/// An account that asked nothing for this long is closed: its memory leaves this process.
const IDLE: Duration = Duration::from_secs(30 * 60);

/// For when there is no answerer, and so no templates, yet.
const PAUSED: &str = "A backup is being made right now. Please ask me again in a few minutes.";

const HOUR: Duration = Duration::from_secs(60 * 60);

type Slot = Arc<Mutex<Option<Person>>>;

struct People {
    opts: Opts,
    users: PathBuf,
    cite: Cite,
    open: Mutex<HashMap<String, (Instant, Slot)>>,
}

/// The lock, also after a panic under it: then `reset` puts things right.
fn lock<T>(m: &Mutex<T>, reset: impl FnOnce(&mut T)) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| {
        let mut g = p.into_inner();
        reset(&mut g);
        m.clear_poison();
        g
    })
}

impl People {
    fn slot(&self, account: &str) -> Slot {
        let mut open = lock(&self.open, |_| {});
        open.retain(|name, (used, _)| name == account || used.elapsed() < IDLE);
        let entry = open.entry(account.to_string()).or_insert_with(|| (Instant::now(), Slot::default()));
        entry.0 = Instant::now();
        Arc::clone(&entry.1)
    }
}

impl Peeso for People {
    fn who(&self, key: &str) -> io::Result<Option<Who>> {
        let store = Store::open(&self.opts.conv.accounts)?;
        Ok(store.key(key).map(|k| Who { account: k.account.clone(), key: k.id.clone() }))
    }

    fn answer(&self, who: &Who, asked: &Asked) -> io::Result<Answer> {
        let allow = Store::open(&self.opts.conv.accounts)?.allowance(Some(&who.account), self.opts.conv.device.as_deref());
        let slot = self.slot(&who.account);
        let mut person = lock(&slot, |p| *p = None);
        if person.as_ref().is_none_or(|p| p.outdated(allow)) {
            *person = None;
            *person = Some(match Person::open(&self.opts, &self.users, &who.account, allow, self.cite) {
                // Memory in the first format is rewritten when it is opened, which has to wait.
                Err(e) if maintenance::is_paused(&e) => return Ok(Answer { text: PAUSED.into(), ..Answer::default() }),
                p => p?,
            });
        }
        person.as_mut().expect("opened above").answer(asked)
    }

    fn rest(&self, who: &Who, wait: Duration) -> Option<String> {
        let (slot, until) = (self.slot(&who.account), Instant::now() + wait);
        // Not under the lock for long: the person may already be writing the next message.
        loop {
            if let Some(found) = lock(&slot, |p| *p = None).as_mut()?.found() {
                return found;
            }
            if Instant::now() >= until {
                return None;
            }
            thread::sleep(Duration::from_millis(50));
        }
    }
}

/// Deletes every account's reports that are too old, also of those who don't write any more.
fn old_reports(users: &Path, days: u32) -> io::Result<()> {
    if !users.exists() {
        return Ok(());
    }
    for account in std::fs::read_dir(users)? {
        super::reporting::prune(&account?.path().join("personal.hdc"), days)?;
    }
    Ok(())
}

fn die(msg: &str) -> ! {
    eprintln!("{msg}\nusage:\n{}", super::USAGE);
    process::exit(2)
}

pub fn run(args: &[String]) -> io::Result<()> {
    let (mut users, mut listen) = (PathBuf::from("users"), "0.0.0.0:8717".to_string());
    let (mut api, mut cite, mut rest, mut it) = (false, Cite::Never, Vec::new(), args.iter().peekable());
    while let Some(a) = it.next() {
        let mut value = || it.next().cloned().unwrap_or_else(|| die(&format!("{a} needs a value")));
        match a.as_str() {
            "--api" => api = true,
            // Without a mode it is what it was before there were any.
            "--source-line" => cite = it.next_if(|v| !v.starts_with("--")).map_or(Cite::Always, |v| Cite::named(v).unwrap_or_else(|| die(&format!("--source-line is when-needed, always or never, not \"{v}\"")))),
            "--users" => users = PathBuf::from(value()),
            "--listen" => listen = value(),
            "--personal" | "--account" | "--online" | "--echo" => die(&format!("serve doesn't take {a}: the API key says whose memory is used")),
            _ => rest.push(a.clone()),
        }
    }
    if !api {
        die("serve needs --api");
    }
    // No chat text on disk, so no log of what couldn't be answered either, unless asked for.
    let mut opts = flags(&[vec!["--no-missed".to_string()], rest].concat());
    opts.usage = opts.fairness.as_ref().map(|p| p.usage_table()).transpose()?;
    let address = api::home::listen(&listen)?;
    let trail = api::trail::Trail::open(&PathBuf::from(format!("{}.api.log", opts.conv.accounts.display())), now)?;
    if Store::open(&opts.conv.accounts)?.keys.is_empty() {
        eprintln!("No API keys yet: make one with `peeso-cli account apikey create <account>`.");
    }
    // The message of a panic can quote what someone wrote; where it happened can't.
    std::panic::set_hook(Box::new(|p| {
        eprintln!("(peesoML failed at {})", p.location().map_or_else(|| "an unknown place".into(), ToString::to_string));
    }));
    // From the start, so the first `maintenance flush` already waits for this process.
    if let Some(s) = maintenance::here() {
        if let Err(e) = s.make() {
            eprintln!("(backups can't pause this server, {} can't be written: {e})", s.dir().display());
        }
        thread::spawn(|| loop {
            thread::sleep(Duration::from_secs(1));
            crate::maintenance_cmd::settle();
        });
    }
    let (all, days) = (users.clone(), opts.report_days);
    thread::spawn(move || loop {
        if let Err(e) = old_reports(&all, days) {
            eprintln!("(old reports could not be deleted: {})", e.kind());
        }
        thread::sleep(HOUR);
    });
    let listener = TcpListener::bind(address)?;
    eprintln!("peesoML API on http://{}/v1 for the home network only.", listener.local_addr()?);
    api::serve::run(listener, People { opts, users, cite, open: Mutex::default() }, trail)
}
