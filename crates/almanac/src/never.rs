//! The "never say" list: people and things nothing is told about, and properties that are never
//! told of anyone. One entry per line, an item ID, a property ID or a name, then after a tab
//! anything (what it is, why); `#` starts a comment.

use std::collections::HashSet;
use fs_err as fs;
use std::io;
use std::path::Path;

use crate::{Item, key};

#[derive(Clone, Debug, Default)]
pub struct Never {
    ids: HashSet<String>,
    names: HashSet<String>,
}

impl Never {
    pub fn read(text: &str) -> Self {
        let mut out = Self::default();
        for entry in text.lines().filter(|l| !l.starts_with('#')).filter_map(|l| l.split('\t').next()).map(str::trim).filter(|e| !e.is_empty()) {
            let is_id = entry.strip_prefix(['Q', 'P']).is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
            if is_id { out.ids.insert(entry.into()) } else { out.names.insert(key(entry)) };
        }
        out
    }

    /// The list at `path`; none when there is no such file.
    pub fn open(path: &Path) -> io::Result<Self> {
        match fs::read_to_string(path) {
            Ok(text) => Ok(Self::read(&text)),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e),
        }
    }

    /// Whether an item ID, property ID or name is on the list.
    pub fn has(&self, entry: &str) -> bool {
        self.ids.contains(entry) || !self.names.is_empty() && self.names.contains(&key(entry))
    }

    /// The item without the facts that name someone on the list; `None` when it is on it itself.
    pub fn keep(&self, mut item: Item) -> Option<Item> {
        if self.has(&item.id) || self.has(&item.name) {
            return None;
        }
        item.facts.retain(|f| !self.has(&f.value) && !self.has(f.source.split(' ').next().unwrap_or("")));
        Some(item)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Fact, Prop};

    #[test]
    fn says_nothing_of_what_is_listed() {
        let never = Never::read("# comment\nQ7\tasked for it\nP26\tspouse\nAda Blick\n\n");
        let item = |id: &str, name: &str| Item { id: id.into(), name: name.into(), facts: vec![Fact::new(Prop::Founder, "Áda Blick", "P112 statement x"), Fact::new(Prop::Founded, "in 1998", "P571 statement y")], ..Item::default() };
        assert_eq!(never.keep(item("Q7", "Wug")), None);
        assert_eq!(never.keep(item("Q8", "ada blick")), None);
        assert_eq!(never.keep(item("Q8", "Wug")).unwrap().facts.len(), 1);
        assert!(never.has("P26") && !never.has("P2"));
    }
}
