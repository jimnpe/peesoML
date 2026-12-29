//! The quarantine for facts read online: `online.hdc` and its records, never the base images.
//! A record keeps the fact and where it was read (URL, page title, site, date fetched,
//! licence), never page text. A fact is trusted once two or more independent sites agree on
//! it, or the user approves it; until then it is "read online, not yet confirmed". Every
//! change rebuilds the small `online.hdc` image (with `.names`, `.source`, `.edgecredits`),
//! which answers open like any other image, and is logged in `online.hdc.audit.log` (date,
//! action, record id; never content).

use std::collections::{BTreeMap, BTreeSet, HashMap};
use fs_err::{self as fs, File, OpenOptions};
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};

use codec_lang::encode_phrase_with_ngrams;
use storage_mmap::{NodeMeta, RESTING_SALIENCE_Q16, ReadOnlyBase, Relation, SUPERBLOCK_FLAG_READ_ONLY_BASE, SynapseEdge, write_hdc_file_with_flags};

/// Weight of a fact not yet confirmed: exactly the dev list's confidence cut-off, so it can be
/// shown (always with its credit) but never outranks a fact from the base images.
pub const UNCONFIRMED: f32 = 1.0;
/// Weight of a trusted fact (two independent sites, or approved): a curated single source.
pub const TRUSTED: f32 = 2.0;

#[derive(Clone, Debug, PartialEq)]
pub struct Record {
    pub id: u32,
    pub date: String,
    pub approved: bool,
    /// Both as the page writes them ("Hong Kong"); in small letters they name the concepts.
    pub from: String,
    pub relation: Relation,
    pub to: String,
    pub url: String,
    pub title: String,
    pub site: String,
    pub fetched: String,
    pub licence: String,
}

impl Record {
    pub fn key(&self) -> (String, u8, String) {
        (self.from.to_lowercase(), self.relation.id(), self.to.to_lowercase())
    }
}

fn clean(s: &str) -> String {
    s.chars().map(|c| if c.is_control() { ' ' } else { c }).collect::<String>().trim().to_string()
}

/// The site a URL belongs to for independence: the host without `www.` and language or
/// mobile prefixes, cut to its last two labels (en.wikipedia.org and de.m.wikipedia.org are
/// one site; wiki.archlinux.org is archlinux.org).
pub fn site_of(url: &str) -> String {
    let host = url.split("://").nth(1).unwrap_or(url).split(['/', '?', '#', ':']).next().unwrap_or("").to_lowercase();
    let labels: Vec<&str> = host.split('.').collect();
    labels[labels.len().saturating_sub(2)..].join(".")
}

pub struct Store {
    pub path: PathBuf,
    pub records: Vec<Record>,
}

impl Store {
    pub fn records_path(image: &Path) -> PathBuf {
        PathBuf::from(format!("{}.records", image.display()))
    }

    pub fn open(image: &Path) -> io::Result<Self> {
        let text = match fs::read_to_string(Self::records_path(image)) {
            Ok(t) => t,
            Err(e) if e.kind() == io::ErrorKind::NotFound => String::new(),
            Err(e) => return Err(e),
        };
        let mut records = Vec::new();
        for line in text.lines().filter(|l| !l.starts_with('#')) {
            let c: Vec<&str> = line.split('\t').collect();
            if c.len() < 11 {
                continue;
            }
            let (Ok(id), Some(relation)) = (c[0].parse(), Relation::from_name(c[4])) else { continue };
            records.push(Record {
                id,
                date: c[1].into(),
                approved: c[2] == "approved",
                from: c[3].into(),
                relation,
                to: c[5].into(),
                url: c[6].into(),
                title: c[7].into(),
                site: c[8].into(),
                fetched: c[9].into(),
                licence: c[10].into(),
            });
        }
        Ok(Self { path: image.to_path_buf(), records })
    }

    /// Adds a fact read on a page; `None` when this page already gave it.
    pub fn add(&mut self, mut r: Record) -> Option<u32> {
        if self.records.iter().any(|o| o.key() == r.key() && o.url == r.url) {
            return None;
        }
        r.id = self.records.iter().map(|o| o.id).max().unwrap_or(0) + 1;
        self.records.push(r);
        self.records.last().map(|r| r.id)
    }

    /// Distinct independent sites that gave this fact.
    pub fn sites(&self, r: &Record) -> usize {
        self.records.iter().filter(|o| o.key() == r.key()).map(|o| site_of(&o.url)).collect::<BTreeSet<_>>().len()
    }

    /// "approved by you", "confirmed by N sites" or "not yet confirmed".
    pub fn status(&self, r: &Record) -> String {
        if self.records.iter().any(|o| o.key() == r.key() && o.approved) {
            "approved by you".into()
        } else if self.sites(r) >= 2 {
            format!("confirmed by {} sites", self.sites(r))
        } else {
            "not yet confirmed".into()
        }
    }

    pub fn trusted(&self, r: &Record) -> bool {
        self.status(r) != "not yet confirmed"
    }

    pub fn get(&self, id: u32) -> Option<&Record> {
        self.records.iter().find(|r| r.id == id)
    }

    pub fn delete(&mut self, id: u32) -> Option<Record> {
        let at = self.records.iter().position(|r| r.id == id)?;
        Some(self.records.remove(at))
    }

    pub fn approve(&mut self, id: u32) -> bool {
        self.records.iter_mut().find(|r| r.id == id).map(|r| r.approved = true).is_some()
    }

    /// Changes `from`, `relation` or `to` of a record.
    pub fn edit(&mut self, id: u32, field: &str, value: &str) -> Result<(), String> {
        let r = self.records.iter_mut().find(|r| r.id == id).ok_or("no such online fact")?;
        match field {
            "from" => r.from = clean(value).to_lowercase(),
            "to" => r.to = clean(value).to_lowercase(),
            "relation" => r.relation = Relation::from_name(value).ok_or("unknown relation")?,
            _ => return Err("fields: from, relation, to".into()),
        }
        Ok(())
    }

    /// One line per record for `peeso memory list`.
    pub fn describe(&self, r: &Record) -> String {
        format!("o{} [read online, {}] {} {} {} — \"{}\" on {} ({}, fetched {}, licence {})", r.id, self.status(r), r.from, r.relation.name(), r.to, r.title, r.site, r.url, r.fetched, r.licence)
    }

    /// Appends to the audit log (date, action, record id).
    pub fn log(&self, action: &str, id: u32) -> io::Result<()> {
        let _leave = maintenance::writing()?;
        let mut f = OpenOptions::new().create(true).append(true).open(format!("{}.audit.log", self.path.display()))?;
        writeln!(f, "{}\t{action}\to{id}", crate::today())
    }

    /// Writes the records and rebuilds the image.
    pub fn save(&self) -> io::Result<()> {
        let _leave = maintenance::writing()?;
        if let Some(dir) = self.path.parent().filter(|d| !d.as_os_str().is_empty()) {
            fs::create_dir_all(dir)?;
        }
        let mut out = String::from("# id\tdate\tstatus\tfrom\trelation\tto\turl\ttitle\tsite\tfetched\tlicence (facts only; no page text)\n");
        for r in &self.records {
            let status = if r.approved { "approved" } else { "read" };
            let cols = [r.id.to_string(), r.date.clone(), status.into(), r.from.clone(), r.relation.name().into(), r.to.clone(), r.url.clone(), r.title.clone(), r.site.clone(), r.fetched.clone(), r.licence.clone()];
            out.push_str(&cols.iter().map(|c| clean(c)).collect::<Vec<_>>().join("\t"));
            out.push('\n');
        }
        fs::write(Self::records_path(&self.path), out)?;
        self.write_image()
    }

    fn write_image(&self) -> io::Result<()> {
        let mut ids: HashMap<String, usize> = HashMap::new();
        let mut names: Vec<String> = Vec::new();
        let mut written: HashMap<String, String> = HashMap::new();
        let mut edges: BTreeMap<(usize, usize, u8), (bool, Vec<String>)> = BTreeMap::new();
        for r in &self.records {
            let mut node = |n: &str| {
                let low = n.to_lowercase();
                if low != n {
                    written.insert(low.clone(), n.to_string());
                }
                *ids.entry(low.clone()).or_insert_with(|| {
                    names.push(low);
                    names.len() - 1
                })
            };
            let (a, b) = (node(&r.from), node(&r.to));
            let credit = format!("\"{}\" on {} ({}, fetched {}, licence {}; {})", r.title, r.site, r.url, r.fetched, r.licence, self.status(r));
            let e = edges.entry((a, b, r.relation.id())).or_default();
            e.0 |= self.trusted(r);
            if !e.1.contains(&credit) {
                e.1.push(credit);
            }
        }
        type Link<'e> = (usize, u8, bool, &'e Vec<String>);
        let mut adj: Vec<Vec<Link>> = vec![Vec::new(); names.len()];
        for ((a, b, rel), (trusted, credits)) in &edges {
            adj[*a].push((*b, *rel, *trusted, credits));
        }
        let (mut metas, mut flat) = (Vec::new(), Vec::new());
        let mut credits = BufWriter::new(File::create(format!("{}.edgecredits", self.path.display()))?);
        for (i, list) in adj.iter().enumerate() {
            let edge_start = flat.len() as u32;
            for (b, rel, trusted, c) in list {
                let w = if *trusted { TRUSTED } else { UNCONFIRMED };
                flat.push(SynapseEdge { target_idx: *b as u32, weight_q15: (w * 3_276.8).round() as i16, delay_ticks: 1, plasticity_flags: 0 }.with_relation(Relation::from_id(*rel)));
                writeln!(credits, "{}", c.join("; "))?;
            }
            let concept_id = overlay_id(&names[i]);
            metas.push(NodeMeta { concept_id, edge_start, edge_len: list.len() as u16, flags: ReadOnlyBase as u16, base_potential: 0.10, base_salience_q16: RESTING_SALIENCE_Q16, plasticity_flags: 0, tag: 0, last_spike_tick: 0 });
        }
        credits.flush()?;
        let vectors: Vec<_> = names.iter().map(|n| encode_phrase_with_ngrams(n)).collect();
        write_hdc_file_with_flags(&self.path, SUPERBLOCK_FLAG_READ_ONLY_BASE, &vectors, &metas, &flat)?;
        let mut nf = BufWriter::new(File::create(format!("{}.names", self.path.display()))?);
        for (m, n) in metas.iter().zip(&names) {
            writeln!(nf, "{}\t{n}{}", m.concept_id, written.get(n).map(|w| format!("\t{w}")).unwrap_or_default())?;
        }
        nf.flush()?;
        fs::write(format!("{}.source", self.path.display()), "dataset = read online\nnote = facts read on web pages; each fact's page, site, date and licence is in .edgecredits\n")
    }
}

/// Node ids of the overlay: FNV-1a of `online:<name>`, never 0.
fn overlay_id(name: &str) -> u64 {
    let mut h = 0xCBF2_9CE4_8422_2325u64;
    for &b in format!("online:{name}").as_bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01B3);
    }
    h.max(1)
}
