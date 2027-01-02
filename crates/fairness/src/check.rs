//! One place that judges a fact: its usage labels and whether it is quarantined, and why.
//! Order: a reviewer's decision first (quarantine or release), then the user's own flag, then
//! the group-stereotype rule. Usage labels are reported alongside.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use storage_mmap::Relation;

use crate::groups::Groups;
use crate::labels::Labels;
use crate::review::{Flags, Reviewed};
use crate::usage::UsageTable;
use crate::wording::Wording;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reason {
    /// A group of people with a stereotype relation (the category).
    Stereotype(String),
    /// Flagged by this user with `wrong` (flag id), awaiting or after approval.
    Flagged(u64),
    /// Quarantined for everyone after review (the reviewer's note).
    Reviewed(String),
    /// A fact with stronger evidence rules it out (that fact).
    Contradicted(String),
}

impl Reason {
    pub fn kind(&self) -> &'static str {
        match self {
            Reason::Stereotype(_) => "group stereotype",
            Reason::Flagged(_) => "flagged by you",
            Reason::Reviewed(_) => "quarantined after review",
            Reason::Contradicted(_) => "contradicted",
        }
    }
    pub fn describe(&self) -> String {
        match self {
            Reason::Stereotype(c) => format!("group stereotype ({c})"),
            Reason::Flagged(id) => format!("flagged by you (flag {id})"),
            Reason::Reviewed(n) => format!("quarantined after review ({n})"),
            Reason::Contradicted(by) => format!("contradicted (stronger evidence: {by})"),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Assessment {
    pub labels: Labels,
    /// Which senses gave the labels, with their source ("slang (Wiktionary, noun sense 3 of \"x\")").
    pub usage: String,
    pub quarantine: Option<Reason>,
    /// A reviewer released this fact from an automatic quarantine or label.
    pub released: bool,
}

impl Assessment {
    /// Left out of normal answers.
    pub fn hidden(&self) -> bool {
        !self.released && (self.quarantine.is_some() || self.labels.hidden())
    }
}

pub struct Check {
    /// The same for everyone, and large, so a server shares it.
    pub usage: Arc<UsageTable>,
    pub groups: Groups,
    pub flags: Flags,
    pub reviewed: Reviewed,
    /// Wording about peoples in definitions (`people-wording.tsv`, beside the groups).
    pub wording: Wording,
    /// The shared audit trail (next to the review file).
    pub audit: PathBuf,
}

/// Where the fairness check's files are.
#[derive(Clone, Debug)]
pub struct Paths {
    pub usage: Option<PathBuf>,
    pub groups: PathBuf,
    pub relations: PathBuf,
    pub reviewed: PathBuf,
}

impl Default for Paths {
    fn default() -> Self {
        Self {
            usage: Some(PathBuf::from("data/fairness/usage.tsv.gz")),
            groups: PathBuf::from("data/fairness/groups.tsv"),
            relations: PathBuf::from("data/fairness/stereotype-relations.tsv"),
            reviewed: PathBuf::from("fairness.reviewed.tsv"),
        }
    }
}

impl Paths {
    /// The lists and the usage table from another folder (an installed copy of `data/fairness`).
    pub fn set_dir(&mut self, dir: &Path) {
        self.usage = Some(dir.join("usage.tsv.gz"));
        self.groups = dir.join("groups.tsv");
        self.relations = dir.join("stereotype-relations.tsv");
    }

    pub fn usage_table(&self) -> io::Result<Arc<UsageTable>> {
        Ok(Arc::new(self.usage.as_deref().map(UsageTable::load).transpose()?.unwrap_or_default()))
    }
}

pub fn audit_path(reviewed: &Path) -> PathBuf {
    reviewed.with_file_name("fairness.audit.log")
}

impl Check {
    /// `personal` is the user's personal image (their flags sit next to it).
    pub fn open(p: &Paths, personal: &Path) -> io::Result<Self> {
        Self::open_with(p, personal, p.usage_table()?)
    }

    /// With a usage table that is already loaded.
    pub fn open_with(p: &Paths, personal: &Path, usage: Arc<UsageTable>) -> io::Result<Self> {
        Ok(Self {
            usage,
            groups: Groups::load(&p.groups, &p.relations)?,
            flags: Flags::open(&Flags::path_for(personal))?,
            reviewed: Reviewed::open(&p.reviewed)?,
            wording: Wording::load(&p.groups.with_file_name("people-wording.tsv"))?,
            audit: audit_path(&p.reviewed),
        })
    }

    /// The fact `from REL to`, as stored (direction of the edge, not of the question);
    /// `dictionary`: it was read from Wiktionary or WordNet (see `UsageTable::tag`).
    pub fn assess(&self, from: &str, relation: Relation, to: &str, dictionary: bool) -> Assessment {
        let mut a = Assessment::default();
        if let Some(tag) = self.usage.tag(from, to, dictionary) {
            a.labels = tag.labels;
            a.usage = tag.describe();
        }
        let rel = relation.name();
        match self.reviewed.decision(from, rel, to) {
            Some((true, note)) => a.quarantine = Some(Reason::Reviewed(note.to_string())),
            Some((false, _)) => a.released = true,
            None => {}
        }
        if a.quarantine.is_none()
            && let Some(f) = self.flags.flagged(from, rel, to)
        {
            a.quarantine = Some(Reason::Flagged(f.id));
            a.released = false;
        }
        if a.quarantine.is_none() && !a.released {
            a.quarantine = self.groups.stereotype(from, relation, dictionary).map(|c| Reason::Stereotype(c.to_string()));
        }
        a
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn order_of_decisions() {
        let dir = std::env::temp_dir().join(format!("peeso_fair_check_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("g.tsv"), "age\tbars\tbar.n.01\n").unwrap();
        std::fs::write(dir.join("r.tsv"), "HasProperty\n").unwrap();
        std::fs::write(dir.join("u.tsv"), "foo\tslang\tWiktionary\tnoun sense 2\t0\tqux\n").unwrap();
        let p = Paths { usage: Some(dir.join("u.tsv")), groups: dir.join("g.tsv"), relations: dir.join("r.tsv"), reviewed: dir.join("rev.tsv") };
        let mut c = Check::open(&p, &dir.join("p.hdc")).unwrap();
        let a = c.assess("bars", Relation::HasProperty, "loud", false);
        assert_eq!(a.quarantine, Some(Reason::Stereotype("age".into())));
        assert!(a.hidden());
        let s = c.assess("foo", Relation::IsA, "qux", true);
        assert!(s.hidden() && s.quarantine.is_none() && s.usage.contains("Wiktionary"));
        assert!(!c.assess("foo", Relation::IsA, "animal", true).hidden());
        c.reviewed.add("2026-12-21", "release", "bars", "HasProperty", "loud", "ok").unwrap();
        assert!(!c.assess("bars", Relation::HasProperty, "loud", false).hidden());
        let id = c.flags.add("2026-12-21", "cat", "IsA", "pet", "x", "").unwrap();
        assert_eq!(c.assess("cat", Relation::IsA, "pet", false).quarantine, Some(Reason::Flagged(id)));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
