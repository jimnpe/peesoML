//! `peeso-cli setup`: what is set once for a user and kept next to their memory
//! (`<personal>.settings`): their country, and whether a crisis may look it up.

use std::io;
use std::path::{Path, PathBuf};
use std::process;

use answer::crisis;
use understand::store::{beside, read, write};

pub const USAGE: &str = "  peeso-cli setup [--country <code or name> | --country none] [--crisis-lookup on|off] [--personal personal.hdc]   show or change your country and the crisis lookup";

const ABOUT: &str = "\
If a message sounds like someone is in danger, peesoML gives the helpline of the country you are in.

- With a country set here, it uses that one and contacts nobody.
- With none set, it shows its best guess (from your time zone) at once, and at the same moment
  looks the country up from your IP address, to correct the number if the guess was wrong.
  One request goes to api.country.is. It sees your IP address, as any website does, and nothing
  you wrote. The lookup is logged in your audit trail with its time and country, not the address.
- `--crisis-lookup off` switches that lookup off; then only the time zone is used.
";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settings {
    pub country: Option<String>,
    pub crisis_lookup: bool,
}

impl Settings {
    /// What is missing or can't be read keeps its default: the safer one.
    pub fn open(personal: &Path) -> Self {
        let rows = read(&beside(personal, ".settings")).unwrap_or_default();
        let get = |k: &str| rows.iter().find(|r| r.len() == 2 && r[0] == k).map(|r| r[1].clone());
        Self { country: get("country"), crisis_lookup: get("crisis-lookup").is_none_or(|v| v != "off") }
    }

    fn save(&self, personal: &Path) -> io::Result<()> {
        let mut rows: Vec<Vec<String>> = self.country.iter().map(|c| vec!["country".into(), c.clone()]).collect();
        if !self.crisis_lookup {
            rows.push(vec!["crisis-lookup".into(), "off".into()]);
        }
        write(&beside(personal, ".settings"), "set with peeso-cli setup", rows.into_iter())
    }
}

fn die(msg: &str) -> ! {
    eprintln!("{msg}\nusage:\n{USAGE}");
    process::exit(2)
}

pub fn run(args: &[String]) -> io::Result<()> {
    let mut personal = PathBuf::from("personal.hdc");
    let mut country = None;
    let mut lookup = None;
    let mut it = args.iter();
    while let Some(flag) = it.next() {
        if flag == "--accept-adults-only" {
            continue;
        }
        let v = it.next().unwrap_or_else(|| die(&format!("{flag} needs a value")));
        match flag.as_str() {
            "--personal" => personal = PathBuf::from(v),
            // Read by `account_cmd`, which handles the adults-only side of setup.
            "--accounts" | "--terms" => {}
            "--country" => country = Some(v.trim().to_string()).filter(|c| !c.is_empty()).or_else(|| die("--country needs a value")),
            "--crisis-lookup" => lookup = Some(match v.as_str() { "on" => true, "off" => false, _ => die("say on or off") }),
            other => die(&format!("Unknown option: {other}")),
        }
    }
    let mut s = Settings::open(&personal);
    let change = country.is_some() || lookup.is_some();
    if let Some(c) = country {
        s.country = (c != "none").then_some(c);
    }
    s.crisis_lookup = lookup.unwrap_or(s.crisis_lookup);
    if change {
        s.save(&personal)?;
    }
    println!("{ABOUT}");
    match s.country.as_deref().map(|c| (c, crisis::of_country(c))) {
        Some((_, Some(l))) => println!("Country: {}. Helpline: {}. Emergency: {}.", l.country, l.what, l.emergency),
        Some((c, None)) => println!("Country: {c}. No helpline is stored for it, so peesoML would name the emergency services and an international directory."),
        None => println!("Country: not set."),
    }
    println!("Lookup in a crisis: {}.", match (s.crisis_lookup, s.country.is_some()) { (false, _) => "off", (true, true) => "on, but not needed while a country is set", _ => "on" });
    Ok(())
}
