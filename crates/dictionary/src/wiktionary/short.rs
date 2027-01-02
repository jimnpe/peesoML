//! Which entries are abbreviations or technical names: a proper noun written in capitals or with
//! digits ("DHCP", "IPv6"), or a definition that says "initialism of" and the like. What stands
//! for a place or a person's name is left out, and so is one spelled like a word such as "who".

use std::collections::{HashMap, HashSet};

use fairness::wiktionary::WikiSense;

use crate::{ABBR, POS, Sense, TECH};

/// How a definition says it is short for something.
const OF: [&str; 6] = ["initialism of", "init of", "abbreviation of", "abbr of", "abbrev of", "acronym of"];
/// The same as it reads once the markup is gone.
const SAID: [&str; 3] = ["initialism of ", "abbreviation of ", "acronym of "];
/// Labels of computing, and words in what is stood for that show it where no label does.
const COMPUTING: [&str; 13] = [
    "comput", "network", "internet", "software", "programming", "databases", "electronics",
    // The fields of computing that have labels of their own.
    "cryptograph", "artificial intelligence", "machine learning", "cybersecurity", "information technology", "information science",
];
const COMPUTED: [&str; 9] = ["computer", "network", "software", "data", "protocol", "disk", "file system", "storage", "information technology"];

#[derive(Default)]
pub(super) struct Short {
    /// Pages that are a place or a person's name.
    named: HashSet<String>,
    /// Words in small letters with no entry in the file: pronouns and the like.
    other_words: HashSet<String>,
    with_entry: HashSet<String>,
    /// Proper nouns of several words, kept only when an abbreviation stands for one.
    long: HashMap<String, (String, String)>,
}

/// Written in capitals or with digits: "NTFS", "IPv6"; not "McDonald" or "New York".
fn written_short(title: &str) -> bool {
    let (mut big, mut small, mut digit) = (0, 0, false);
    for c in title.chars() {
        big += usize::from(c.is_uppercase());
        small += usize::from(c.is_lowercase());
        digit |= c.is_ascii_digit();
    }
    !title.contains(' ') && (big >= 2 && big >= small || digit && big >= 1)
}

/// What a definition as said stands for.
fn stands_for(definition: &str) -> Option<&str> {
    let rest = SAID.iter().find_map(|s| definition.strip_prefix(s))?;
    Some(rest.split([',', ';', ':', '(']).next().unwrap_or(rest).trim())
}

impl Short {
    pub fn seen(&mut self, s: &WikiSense) {
        if ["{{place|", "{{surname", "{{given name", "{{historical given name"].iter().any(|t| s.markup.contains(t)) {
            self.named.insert(s.title.to_lowercase());
        }
        if s.title == s.word {
            match super::pos_of(&s.pos) {
                Some(_) => self.with_entry.insert(s.word.clone()),
                None => self.other_words.insert(s.word.clone()),
            };
        }
    }

    /// Short for pornography or for the abuse of children: never volunteered as a meaning.
    pub fn unsaid(definition: &str) -> bool {
        // Its name says so: "not safe for work; … pornography" is a warning, not the thing.
        let d = definition.split([';', ':', '.']).next().unwrap_or(definition).to_lowercase();
        ["porn", "pedophil", "paedophil", "minor-attracted"].iter().any(|w| d.contains(w))
    }

    /// `ABBR` or `TECH` for an abbreviation or technical name, else nothing.
    pub fn kind(&self, s: &WikiSense, pos: &str) -> Option<&'static str> {
        let markup = s.markup.to_lowercase();
        let of = OF.iter().any(|t| markup.contains(&format!("{{{{{t}|")));
        let proper = pos == ABBR && written_short(&s.title);
        let listed = matches!(s.pos.as_str(), "abbreviation" | "initialism" | "acronym") && written_short(&s.title);
        if !(of || proper || listed) {
            return None;
        }
        // What people type at each other online isn't a computing term.
        let labelled = |all: &[&str]| s.labels.iter().any(|l| all.iter().any(|c| l.to_lowercase().contains(c)));
        let tech = !labelled(&["texting", "slang"]) && (labelled(&COMPUTING) || COMPUTED.iter().any(|c| markup.contains(c)));
        Some(if tech { TECH } else { ABBR })
    }

    pub fn long_name(&mut self, title: &str, definition: String) {
        if title.contains(' ') {
            self.long.entry(title.to_lowercase()).or_insert((title.to_string(), definition));
        }
    }

    /// Takes out what doesn't stay and adds the long names that are stood for.
    pub fn finish(mut self, out: &mut Vec<Sense>) {
        let ordinary: HashSet<&String> = self.other_words.difference(&self.with_entry).collect();
        out.retain(|s| {
            !s.is_short() || !ordinary.contains(&s.word.to_lowercase()) && stands_for(&s.definition).is_none_or(|l| !self.named.contains(&l.to_lowercase()))
        });
        let wanted: Vec<String> = out.iter().filter(|s| s.is_short()).filter_map(|s| stands_for(&s.definition)).map(str::to_lowercase).collect();
        for name in wanted {
            if let Some((word, definition)) = self.long.remove(&name)
                && !self.named.contains(&name)
            {
                out.push(Sense { word, pos: POS[0].into(), uses: 0, definition });
            }
        }
    }
}
