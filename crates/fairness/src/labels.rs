//! Usage labels: how a word sense is used (slang, derogatory, ...), mapped from each source's
//! own label names through the reviewable file `data/fairness/usage-labels.tsv`.

use std::collections::HashMap;
use fs_err as fs;
use std::io;
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Label {
    Slang,
    Derogatory,
    Slur,
    Offensive,
    Vulgar,
    Informal,
    Dated,
}

impl Label {
    pub const ALL: [Label; 7] = [Label::Slang, Label::Derogatory, Label::Slur, Label::Offensive, Label::Vulgar, Label::Informal, Label::Dated];

    pub fn name(self) -> &'static str {
        match self {
            Label::Slang => "slang",
            Label::Derogatory => "derogatory",
            Label::Slur => "slur",
            Label::Offensive => "offensive",
            Label::Vulgar => "vulgar",
            Label::Informal => "informal",
            Label::Dated => "dated",
        }
    }

    pub fn from_name(s: &str) -> Option<Label> {
        Self::ALL.into_iter().find(|l| l.name() == s)
    }

    /// Facts in this sense are left out of normal answers (shown only when the question asks
    /// for slang or informal meanings). Informal and dated senses are tagged but still used.
    pub fn hidden(self) -> bool {
        !matches!(self, Label::Informal | Label::Dated)
    }

    fn bit(self) -> u8 {
        1 << Self::ALL.iter().position(|&l| l == self).unwrap_or(0)
    }
}

/// A set of labels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Labels(pub u8);

impl Labels {
    pub fn add(&mut self, l: Label) {
        self.0 |= l.bit();
    }
    pub fn has(self, l: Label) -> bool {
        self.0 & l.bit() != 0
    }
    pub fn is_empty(self) -> bool {
        self.0 == 0
    }
    pub fn union(self, o: Labels) -> Labels {
        Labels(self.0 | o.0)
    }
    pub fn iter(self) -> impl Iterator<Item = Label> {
        Label::ALL.into_iter().filter(move |&l| self.has(l))
    }
    /// Any label that keeps a fact out of normal answers.
    pub fn hidden(self) -> bool {
        self.iter().any(Label::hidden)
    }
    /// "slang, derogatory".
    pub fn names(self) -> String {
        self.iter().map(Label::name).collect::<Vec<_>>().join(", ")
    }
    /// Parses "slang,derogatory" (unknown names are ignored).
    pub fn parse(s: &str) -> Labels {
        let mut l = Labels::default();
        for n in s.split(',').filter_map(|n| Label::from_name(n.trim())) {
            l.add(n);
        }
        l
    }
    pub fn to_field(self) -> String {
        self.iter().map(Label::name).collect::<Vec<_>>().join(",")
    }
}

/// (source, the source's own label) → our label.
#[derive(Clone, Debug, Default)]
pub struct LabelMap {
    map: HashMap<(String, String), Label>,
}

impl LabelMap {
    /// `source<TAB>raw label<TAB>usage label` lines; `#` starts a comment.
    pub fn parse(text: &str) -> io::Result<Self> {
        let mut map = HashMap::new();
        for (n, line) in text.lines().enumerate().filter(|(_, l)| !l.trim().is_empty() && !l.starts_with('#')) {
            let c: Vec<&str> = line.split('\t').collect();
            let bad = || io::Error::new(io::ErrorKind::InvalidData, format!("usage labels line {}: {line}", n + 1));
            let (Some(src), Some(raw), Some(label)) = (c.first(), c.get(1), c.get(2)) else { return Err(bad()) };
            let label = Label::from_name(label.trim()).ok_or_else(bad)?;
            map.insert((src.trim().to_string(), raw.trim().to_lowercase()), label);
        }
        Ok(Self { map })
    }

    pub fn load(path: &Path) -> io::Result<Self> {
        Self::parse(&fs::read_to_string(path)?)
    }

    pub fn get(&self, source: &str, raw: &str) -> Option<Label> {
        self.map.get(&(source.to_string(), raw.trim().to_lowercase())).copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_and_sets() {
        let m = LabelMap::parse("# c\nwordnet\tethnic_slur\tslur\nwiktionary\tColloquial\tinformal\n").unwrap();
        assert_eq!(m.get("wordnet", "ethnic_slur"), Some(Label::Slur));
        assert_eq!(m.get("wiktionary", "colloquial"), Some(Label::Informal));
        assert_eq!(m.get("wiktionary", "slang"), None);
        let l = Labels::parse("slang,dated");
        assert!(l.hidden() && l.has(Label::Dated) && !l.has(Label::Slur));
        assert!(!Labels::parse("informal,dated").hidden());
        assert_eq!(Labels::parse(&l.to_field()), l);
    }
}
