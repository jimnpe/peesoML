//! `peeso-cli setup`, `account` and `device`: the adults-only confirmation, accounts, devices
//! and content levels (crate `content`). Each command shows the clause from `data/terms/`
//! and needs the tick (`--accept-adults-only` or `--confirm-18`); nothing is pre-ticked.

use std::io;
use std::path::{Path, PathBuf};
use std::process;

use content::accounts::Store;
use content::{Level, clause_version};

pub const USAGE: &str = "  peeso-cli setup --accept-adults-only [--accounts accounts.json] [--terms data/terms]
  peeso-cli account create <name> (--confirm-18 | --confirmed-by <admin>) [--admin] [--country <code> --personal personal.hdc] | set <name> profanity|adult-factual on|off | list  [--accounts accounts.json]
  peeso-cli account apikey create <account> | list | revoke <id>  [--accounts accounts.json]   keys for `serve --api`
  peeso-cli device add <name> --confirm-18 [--shared] | set <name> profanity|adult-factual on|off --by <admin>  [--accounts accounts.json]";

fn die(msg: &str) -> ! {
    eprintln!("{msg}");
    process::exit(2)
}

/// The clause text and its version.
fn clause(terms: &Path, short: bool) -> io::Result<(String, String)> {
    let text = std::fs::read_to_string(terms.join(if short { "adults-only-short.txt" } else { "adults-only.txt" }))?;
    let v = clause_version(&text);
    Ok((text.trim().to_string(), v))
}

fn level(s: &str) -> Level {
    match s {
        "profanity" => Level::Profanity,
        "adult-factual" => Level::AdultFactual,
        _ => die("the level is profanity or adult-factual"),
    }
}

fn on_off(s: &str) -> bool {
    match s {
        "on" => true,
        "off" => false,
        _ => die("say on or off"),
    }
}

pub fn run(cmd: &str, args: &[String]) -> io::Result<()> {
    let flag = |f: &str| args.iter().any(|a| a == f);
    let get = |f: &str| args.iter().position(|a| a == f).and_then(|i| args.get(i + 1)).cloned();
    let store_path = PathBuf::from(get("--accounts").unwrap_or_else(|| "accounts.json".into()));
    let terms = PathBuf::from(get("--terms").unwrap_or_else(|| "data/terms".into()));
    let mut s = Store::open(&store_path)?;
    let pos: Vec<&str> = args.iter().map(String::as_str).take_while(|a| !a.starts_with("--")).collect();
    // The country and crisis-lookup settings live beside the personal store (`setup_cmd`).
    match (cmd, pos.as_slice()) {
        // Without the tick, `setup` shows or changes the country settings, and points to the
        // adults-only clause while first-time setup is not done.
        ("setup", []) if !flag("--accept-adults-only") => {
            crate::setup_cmd::run(args)?;
            if s.setup.is_none() {
                println!("\nFirst-time setup is not done: read the adults-only clause and confirm with `peeso-cli setup --accept-adults-only`.");
            }
        }
        ("setup", []) => {
            let (text, v) = clause(&terms, false)?;
            println!("{text}\n");
            s.accept_setup(flag("--accept-adults-only"), &v).map_err(|e| { eprintln!("{e}. Run again with --accept-adults-only to confirm."); e })?;
            println!("Setup confirmed (clause {}).", &v[..12]);
            if flag("--country") || flag("--crisis-lookup") {
                crate::setup_cmd::run(args)?;
            }
        }
        ("account", ["create", name]) => {
            let (text, v) = clause(&terms, false)?;
            println!("{text}\n");
            s.create_account(name, flag("--confirm-18"), get("--confirmed-by").as_deref(), flag("--admin"), &v)?;
            println!("Account {name} created. Profanity and adult-factual content are off.");
            // `--country <code> [--personal <file>]`: the account's country for the crisis line.
            if let Some(c) = get("--country") {
                let mut rest = vec!["--country".to_string(), c];
                rest.extend(get("--personal").map(|p| ["--personal".to_string(), p]).into_iter().flatten());
                crate::setup_cmd::run(&rest)?;
            }
        }
        ("account", ["set", name, lvl, state]) => {
            s.set_account_level(name, level(lvl), on_off(state))?;
            println!("{name}: {lvl} {state}.");
        }
        ("account", ["list"]) => {
            for a in &s.accounts {
                println!("{}{}: profanity {}, adult-factual {}; 18+ confirmed {} by {}", a.name, if a.admin { " (admin)" } else { "" }, a.allow.profanity, a.allow.adult_factual, a.adult.time, a.adult.by);
            }
            for d in &s.devices {
                println!("device {}{}: profanity {}, adult-factual {}", d.name, if d.shared { " (shared)" } else { "" }, d.allow.profanity, d.allow.adult_factual);
            }
        }
        ("account", ["apikey", "create", name]) => {
            let (key, id) = s.create_key(name)?;
            println!("API key {id} for {name}. It opens {name}'s personal memory and is shown only now:\n{key}");
        }
        ("account", ["apikey", "list"]) => {
            for k in &s.keys {
                println!("{}: {}, created {}", k.id, k.account, k.created);
            }
            if s.keys.is_empty() {
                println!("No API keys.");
            }
        }
        ("account", ["apikey", "revoke", id]) => {
            let who = s.revoke_key(id)?;
            println!("API key {id} of {who} no longer works.");
        }
        ("device", ["add", name]) => {
            let (text, v) = clause(&terms, true)?;
            println!("{text}\n");
            s.add_device(name, flag("--shared"), flag("--confirm-18"), &v)?;
            println!("Device {name} added{}.", if flag("--shared") { " as shared: general content only until an admin changes it" } else { "" });
        }
        ("device", ["set", name, lvl, state]) => {
            let by = get("--by").unwrap_or_else(|| die("--by <admin> is required"));
            s.set_device_level(name, &by, level(lvl), on_off(state))?;
            println!("{name}: {lvl} {state}.");
        }
        _ => die(&format!("usage:\n{USAGE}")),
    }
    Ok(())
}
