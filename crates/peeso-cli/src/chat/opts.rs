//! What the flags of `chat`, `think`, `answer-dev` and `serve` ask for.

use std::path::{Path, PathBuf};
use std::process;
use std::sync::Arc;

use answer::{Config, Sources};

use super::converse;
use super::offers::Search;
use crate::setup_cmd::Settings;

#[derive(Clone)]
pub struct Opts {
    pub sources: Sources,
    pub templates: PathBuf,
    pub personal: PathBuf,
    pub dev: PathBuf,
    pub cfg: Config,
    pub echo: bool,
    pub senses: bool,
    pub min_shared: usize,
    pub search: Search,
    pub missed: bool,
    pub think: bool,
    /// Days a report of a bad reply is kept (0: until it is deleted).
    pub report_days: u32,
    pub country: Option<String>,
    pub locate: bool,
    pub crisis_lookup: bool,
    pub inherit: bool,
    pub conv: converse::Settings,
    pub fairness: Option<fairness::Paths>,
    /// The usage table, when it is already loaded (`serve` shares it between accounts).
    pub usage: Option<Arc<fairness::UsageTable>>,
}

impl Opts {
    /// The same for the person whose memory is at `personal`, with their own settings.
    pub fn for_person(mut self, personal: &Path) -> Self {
        self.personal = personal.to_path_buf();
        // Set for this run, else for this container, else at setup.
        let kept = Settings::open(personal);
        self.country = self.country.or_else(|| std::env::var("PEESO_COUNTRY").ok().filter(|c| !c.trim().is_empty())).or(kept.country);
        self.crisis_lookup &= kept.crisis_lookup;
        self
    }
}

pub fn parse(args: &[String]) -> Opts {
    let o = flags(args);
    let personal = o.personal.clone();
    o.for_person(&personal)
}

/// The flags alone, before anyone's settings.
pub fn flags(args: &[String]) -> Opts {
    let mut o = Opts {
        sources: Sources::default(),
        templates: PathBuf::from("data/answer.lang"),
        personal: PathBuf::from("personal.hdc"),
        dev: PathBuf::from("data/answer_dev.tsv"),
        cfg: Config::default(),
        echo: false,
        senses: true,
        min_shared: answer::sense_pool::MIN_SHARED,
        search: Search::Off,
        missed: true,
        think: false,
        report_days: 30,
        country: None,
        locate: false,
        crisis_lookup: true,
        inherit: false,
        conv: converse::Settings::new(),
        fairness: Some(fairness::Paths::default()),
        usage: None,
    };
    let mut i = 0;
    while i < args.len() {
        let flag = args[i].as_str();
        if flag == "--no-fairness" {
            o.fairness = None;
            i += 1;
            continue;
        }
        if matches!(flag, "--search" | "--search-always" | "--missed" | "--no-missed" | "--think" | "--locate" | "--no-crisis-lookup") {
            match flag {
                "--search" if o.search == Search::Off => o.search = Search::Ask,
                "--search-always" => o.search = Search::Always,
                "--missed" | "--no-missed" => o.missed = flag == "--missed",
                "--think" => o.think = true,
                "--locate" => o.locate = true,
                "--no-crisis-lookup" => o.crisis_lookup = false,
                _ => {}
            }
            i += 1;
            continue;
        }
        if flag == "--echo" || flag == "--no-senses" || flag == "--inherit" || flag == "--no-inherit" {
            // Inheritance is off unless asked for; --no-inherit is kept for old scripts.
            o.inherit = (o.inherit || flag == "--inherit") && flag != "--no-inherit";
            o.echo |= flag == "--echo";
            o.senses &= flag != "--no-senses";
            i += 1;
            continue;
        }
        let Some(v) = args.get(i + 1) else {
            eprintln!("{flag} needs a value");
            process::exit(2);
        };
        let num = |v: &str| v.parse::<f32>().unwrap_or_else(|_| { eprintln!("{flag}: not a number"); process::exit(2) });
        match flag {
            "--report-days" => o.report_days = num(v) as u32,
            "--country" => o.country = Some(v.to_string()),
            "--concepts" => o.sources.conceptnet.push(PathBuf::from(v)),
            "--lod" => o.sources.lod.push(PathBuf::from(v)),
            "--wikidata" => o.sources.wikidata.push(PathBuf::from(v)),
            "--online" => o.sources.online.push(PathBuf::from(v)),
            "--pack" => o.sources.packs.push(PathBuf::from(v)),
            "--almanac" => o.sources.almanacs.push(PathBuf::from(v)),
            "--dictionary" => o.sources.dictionaries.push(PathBuf::from(v)),
            "--seed" => o.sources.seed = Some(PathBuf::from(v)),
            "--templates" => o.templates = PathBuf::from(v),
            "--personal" => o.personal = PathBuf::from(v),
            "--dev" => o.dev = PathBuf::from(v),
            "--plain" => o.cfg.plain = num(v),
            "--ratio" => o.cfg.ratio = num(v),
            "--seed-match" => o.cfg.seed_match = num(v),
            "--recall-threshold" => o.cfg.recall = num(v),
            "--min-shared" => o.min_shared = num(v) as usize,
            "--converse" | "--converse-model" | "--data" | "--accounts" | "--account" | "--device" => o.conv.set(flag, v),
            "--usage" | "--groups" | "--reviewed" | "--fairness-dir" => {
                let p = o.fairness.get_or_insert_with(fairness::Paths::default);
                let v = PathBuf::from(v);
                match flag {
                    "--usage" => p.usage = Some(v),
                    "--groups" => p.groups = v,
                    "--fairness-dir" => p.set_dir(&v),
                    _ => p.reviewed = v,
                }
            }
            other => {
                eprintln!("Unknown option: {other}");
                process::exit(2);
            }
        }
        i += 2;
    }
    let s = &o.sources;
    // ConceptNet is the default source only when no knowledge source was named at all, so a
    // base without ConceptNet (the container's first-run base) still answers.
    if s.conceptnet.is_empty() && s.lod.is_empty() && s.wikidata.is_empty() && s.packs.is_empty() && s.seed.is_none() {
        o.sources.conceptnet.push(PathBuf::from("conceptnet.hdc"));
    }
    o
}
