//! Chat's content gate and the conversational engine (off by default).
//!
//! Content: a reply whose text has a profanity or adult-factual word is withheld unless the
//! account (and, on a shared device, the device) allows that level; both are off by default.
//! A reply naming a sensitive topic is never phrased by the engine.
//!
//! The engine (`--converse on` or `PEESO_CONVERSE=1`): for a reply that states facts, the
//! frame chat decided is phrased by the network within 50 ms; whatever fails the check, runs
//! out of time or is bypassed keeps chat's own sentence. Rejected sentences are logged.

use fs_err as fs;
use std::io;
use std::path::PathBuf;

use answer::{Answerer, Reply};
use content::{Allowance, Level, Lists};
use peeso_converse::allowed::Allowed;
use peeso_converse::check::Checker;
use peeso_converse::phrasing::Variants;
use peeso_converse::required::Rules;
use peeso_converse::speak::{Path as Way, Speaker, with_credit};
use peeso_converse::{generate, split};

/// Shown instead of a reply the content settings don't allow.
pub use answer::WITHHELD;

/// Time for the engine on one answer (repo admin: 50 ms).
pub const BUDGET_MS: f64 = 50.0;

#[derive(Clone)]
pub struct Settings {
    pub on: bool,
    pub model: PathBuf,
    pub data: PathBuf,
    pub accounts: PathBuf,
    pub account: Option<String>,
    pub device: Option<String>,
}

impl Settings {
    /// One of chat's engine and content flags.
    pub fn set(&mut self, flag: &str, v: &str) {
        match flag {
            "--converse" if matches!(v, "on" | "off") => self.on = v == "on",
            "--converse" => {
                eprintln!("--converse takes on or off");
                std::process::exit(2)
            }
            "--converse-model" => self.model = PathBuf::from(v),
            "--data" => self.data = PathBuf::from(v),
            "--accounts" => self.accounts = PathBuf::from(v),
            "--account" => self.account = Some(v.to_string()),
            _ => self.device = Some(v.to_string()),
        }
    }

    /// Off unless `--converse on` or `PEESO_CONVERSE=1` (the flag wins).
    pub fn new() -> Self {
        let on = std::env::var("PEESO_CONVERSE").is_ok_and(|v| matches!(v.as_str(), "1" | "on" | "true"));
        Settings { on, model: PathBuf::from("converse-model"), data: PathBuf::from("data"), accounts: PathBuf::from("accounts.json"), account: None, device: None }
    }
}

pub struct Gate {
    lists: Lists,
    allow: Allowance,
    speaker: Option<Speaker>,
    log: PathBuf,
}

fn err<E: std::fmt::Display>(e: E) -> io::Error {
    io::Error::other(e.to_string())
}

impl Gate {
    pub fn open(s: &Settings, log: PathBuf) -> io::Result<Self> {
        let lists = Lists::load(&s.data)?;
        let store = content::accounts::Store::open(&s.accounts)?;
        for (kind, name, known) in [("account", &s.account, s.account.as_deref().is_some_and(|n| store.account(n).is_some())), ("device", &s.device, s.device.as_deref().is_some_and(|n| store.devices.iter().any(|d| d.name == n)))] {
            if name.is_some() && !known {
                return Err(io::Error::new(io::ErrorKind::NotFound, format!("no {kind} {:?} in {}", name.as_deref().unwrap_or(""), s.accounts.display())));
            }
        }
        let allow = store.allowance(s.account.as_deref(), s.device.as_deref());
        let speaker = if s.on { Some(speaker(s, lists.clone(), allow)?) } else { None };
        Ok(Gate { lists, allow, speaker, log })
    }

    pub fn on(&self) -> bool {
        self.speaker.is_some()
    }

    /// Has the answerer pass over what may not be said here.
    pub fn limit(&self, a: &mut Answerer) {
        let (lists, allow) = (self.lists.clone(), self.allow);
        a.levels.set(Box::new(move |text| allow.allows_all(&lists.levels(text))), allow.adult_factual);
    }

    pub fn adult_factual(&self) -> bool {
        self.allow.adult_factual
    }

    /// Whether the reply's text may be shown here.
    pub fn allowed(&self, text: &str) -> bool {
        self.allow.allows_all(&self.lists.levels(text))
    }

    /// The reply as shown: chat's sentence, or the engine's when it passes in time.
    pub fn say(&mut self, a: &Answerer, reply: &Reply) -> io::Result<String> {
        let Some(sp) = self.speaker.as_mut() else { return Ok(reply.text.clone()) };
        let Some(mut f) = generate::frame(a, reply) else { return Ok(reply.text.clone()) };
        f.sensitive = self.lists.levels(&reply.text).contains(&Level::Sensitive);
        let s = sp.say(&f, &reply.text).map_err(err)?;
        if !s.rejections.is_empty() || s.path == Way::Deadline {
            let line = serde_json::json!({"time": content::accounts::now(), "frame": f, "path": s.path, "ms": s.ms, "rejections": s.rejections});
            maintenance::append(&self.log, &line.to_string())?;
        }
        Ok(match s.path {
            Way::Greedy | Way::Beam => with_credit(&s.text, &f),
            _ => reply.text.clone(),
        })
    }
}

/// The check runs without the concept matcher here: loading its name tables costs about
/// 220 MB, over the 150 MB budget. Without it the check is only stricter (the matcher can
/// only let more words through), so more replies keep chat's sentence.
fn speaker(s: &Settings, lists: Lists, allow: Allowance) -> io::Result<Speaker> {
    let conv = s.data.join("converse");
    let variants = Variants::load(&conv.join("phrasing.lang"))?;
    let allowed = Allowed::build(&variants, &fs::read_to_string(conv.join("allowed.txt"))?).map_err(err)?;
    let checker = Checker { rules: Rules::load(&conv.join("required.txt"))?, allowed, memory: None, grammar: None, content: Some((lists, allow)), spans: Some(peeso_converse::spans::Spans::load(&s.model.join("spans.tsv"))?) };
    let names = peeso_converse::names::NameTable::load(&s.model.join("names.tsv")).unwrap_or_default();
    let sensitive = split::parse_list(&fs::read_to_string(conv.join("sensitive.txt"))?);
    let loaded = peeso_converse::nn::train::load(&s.model).map_err(|e| err(format!("conversational engine model {}: {e}", s.model.display())))?;
    Ok(Speaker { loaded, checker, names, sensitive, beam: 3, budget_ms: BUDGET_MS })
}

