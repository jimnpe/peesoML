//! What words mean: a dictionary file made once from Open English WordNet or English Wiktionary,
//! then only read. A lookup is a binary search in the mapped text, so nothing is loaded.
//!
//! File format (UTF-8): comment lines starting with `#`, the first of them
//! `#credit<TAB><name and licence>`, then one sense per line, sorted by the word in small letters:
//! `word<TAB>part of speech<TAB>uses<TAB>definition`. A word's senses keep their dictionary's
//! order; `uses` counts how often the sense was seen in tagged text (0: unknown). Senses labelled
//! slang, derogatory, slur, offensive or vulgar are left out when the file is made.

pub mod list;
pub mod wiktionary;
pub mod wordnet;

use std::io::{self, BufRead, BufReader};
use std::path::Path;

use storage_mmap::SortedLines;

pub const POS: [&str; 4] = ["noun", "verb", "adj", "adv"];
/// The part of speech of a line without a definition: the word is also the name of a place, person
/// or work this dictionary doesn't define.
pub const NAME: &str = "name";
/// The part of speech of a sense of an abbreviation or technical name, written with its capitals
/// ("DHCP", "IPv6"); `TECH` when it is one of computing.
pub const ABBR: &str = "abbr";
pub const TECH: &str = "tech";
/// Said as a comment line in a Wiktionary file made by this version. A file without it was made
/// before senses were marked adult and is built again (see `docker/peeso-base.sh`).
pub const FORMAT: &str = "format 3";
/// A header line `# adult<TAB>word<TAB>definition`: the source files that sense under a sexual
/// subject, so it is shown only where adult-factual content is allowed.
pub const ADULT: &str = "adult\t";
/// Longest definition said, in bytes; a longer one ends at its last whole part.
const LONGEST: usize = 220;

#[derive(Clone, Debug, PartialEq)]
pub struct Sense {
    /// As the dictionary writes it ("PIN").
    pub word: String,
    pub pos: String,
    pub uses: u32,
    pub definition: String,
}

impl Sense {
    fn parse(line: &str) -> Option<Self> {
        let c: Vec<&str> = line.split('\t').collect();
        let [word, pos, uses, definition] = c[..] else { return None };
        Some(Self { word: word.into(), pos: pos.into(), uses: uses.parse().ok()?, definition: definition.into() })
    }

    /// A sense of an abbreviation or technical name.
    pub fn is_short(&self) -> bool {
        self.pos == ABBR || self.pos == TECH
    }

    fn row(&self) -> String {
        format!("{}\t{}\t{}\t{}\n", self.word, self.pos, self.uses, self.definition)
    }
}

pub struct Dictionary {
    lines: SortedLines,
    pub credit: String,
    /// The marked senses, word and definition in small letters.
    adult: Vec<(String, String)>,
}

impl Dictionary {
    pub fn open(path: &Path) -> io::Result<Self> {
        let lines = SortedLines::open(path)?;
        let mut adult = Vec::new();
        for line in BufReader::new(std::fs::File::open(path)?).lines() {
            let line = line?;
            let Some(header) = line.strip_prefix("# ").or_else(|| line.strip_prefix('#')) else { break };
            adult.extend(header.strip_prefix(ADULT).and_then(|m| m.split_once('\t')).map(|(w, d)| (w.to_lowercase(), d.to_lowercase())));
        }
        Ok(Self { credit: lines.credit.clone(), lines, adult })
    }

    /// Whether `text` gives a marked definition: it names the word and quotes the definition.
    pub fn says_adult(&self, text: &str) -> bool {
        let text = text.to_lowercase();
        self.adult.iter().any(|(w, d)| text.contains(d.as_str()) && named(&text, w))
    }

    fn rows(&self, word: &str) -> Vec<Sense> {
        self.lines.equal(&word.to_lowercase(), str::to_lowercase).into_iter().filter_map(Sense::parse).collect()
    }

    /// The senses of exactly this word, in the dictionary's order; not those of an abbreviation
    /// spelled so, which only `shorts` and `all` give.
    pub fn exact(&self, word: &str) -> Vec<Sense> {
        self.rows(word).into_iter().filter(|s| !s.is_short()).collect()
    }

    /// The senses of exactly this word as an abbreviation or technical name.
    pub fn shorts(&self, word: &str) -> Vec<Sense> {
        self.rows(word).into_iter().filter(Sense::is_short).collect()
    }

    /// The senses of the word, else of the word it is a regular form of ("polygons").
    pub fn senses(&self, word: &str) -> Vec<Sense> {
        let word = word.trim();
        let own = self.exact(word);
        if !own.is_empty() {
            return own;
        }
        base_forms(word).into_iter().map(|(w, pos)| self.exact(&w).into_iter().filter(|s| s.pos == pos).collect::<Vec<_>>()).find(|v| !v.is_empty()).unwrap_or_default()
    }
}

/// Whether `text` has `word` as whole words.
fn named(text: &str, word: &str) -> bool {
    let inside = |c: Option<char>| c.is_some_and(char::is_alphanumeric);
    text.match_indices(word).any(|(at, _)| !inside(text[..at].chars().next_back()) && !inside(text[at + word.len()..].chars().next()))
}

/// What `word` may be a regular form of, and the part of speech that makes such forms (WordNet's
/// own rules of detachment).
fn base_forms(word: &str) -> Vec<(String, &'static str)> {
    const RULES: [(&str, &str, &str); 17] = [
        ("ses", "s", "noun"), ("xes", "x", "noun"), ("zes", "z", "noun"), ("ches", "ch", "noun"), ("shes", "sh", "noun"), ("ies", "y", "noun"), ("men", "man", "noun"), ("s", "", "noun"),
        ("ies", "y", "verb"), ("es", "e", "verb"), ("es", "", "verb"), ("s", "", "verb"), ("ed", "e", "verb"), ("ed", "", "verb"), ("ing", "e", "verb"), ("ing", "", "verb"),
        ("er", "", "adj"),
    ];
    let word = word.to_lowercase();
    let cut = |(end, new, pos): &(&str, &str, &'static str)| word.strip_suffix(end).filter(|stem| stem.len() > 1 && !stem.ends_with('s')).map(|stem| (format!("{stem}{new}"), *pos));
    RULES.iter().filter_map(cut).collect()
}

/// The definition as said: whole parts only, up to `LONGEST`.
pub fn shorten(definition: &str) -> &str {
    if definition.len() <= LONGEST {
        return definition;
    }
    let end = (0..=LONGEST).rev().find(|&i| definition.is_char_boundary(i)).unwrap_or(0);
    let cut = &definition[..end];
    cut.rfind(';').or_else(|| cut.rfind(',')).map_or(cut, |i| &cut[..i]).trim_end()
}

/// The definition itself says the word is one normal answers leave out: "(ethnic slur) …",
/// "offensive term for …", without a label a reader could go by.
fn says_hidden(definition: &str) -> bool {
    const BAD: [&str; 12] = ["offensive", "derogatory", "disparaging", "pejorative", "insulting", "contemptuous", "slur", "slurs", "slang", "vulgar", "obscene", "abusive"];
    const NAMING: [&str; 8] = ["term", "terms", "word", "words", "name", "names", "slur", "expression"];
    let lower = definition.to_lowercase();
    let start: Vec<&str> = lower.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).take(8).collect();
    let Some(at) = start.iter().position(|w| BAD.contains(w)) else { return false };
    let aside = lower.starts_with('(') && lower.split(')').next().is_some_and(|a| a.contains(start[at]));
    aside || lower.starts_with("slang for") || start.iter().any(|w| NAMING.contains(w)) && [" for ", " of ", " used "].iter().any(|p| lower.contains(p))
}

/// The dictionary file: `senses` in their dictionary's order, sorted here by word.
pub fn to_text(credit: &str, notes: &[&str], mut senses: Vec<Sense>) -> String {
    senses.retain(|s| !says_hidden(&s.definition) && !s.word.is_empty() && !s.definition.is_empty() && !format!("{}{}", s.word, s.definition).contains(['\t', '\n']) && !s.word.starts_with('#'));
    senses.sort_by_cached_key(|s| s.word.to_lowercase());
    let mut out = format!("#credit\t{credit}\n");
    for n in notes {
        out.push_str(&format!("# {n}\n"));
    }
    senses.iter().for_each(|s| out.push_str(&s.row()));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sense(word: &str, pos: &str, definition: &str) -> Sense {
        Sense { word: word.into(), pos: pos.into(), uses: 0, definition: definition.into() }
    }

    #[test]
    fn a_marked_definition_is_known_when_it_is_given_with_its_word() {
        let path = std::env::temp_dir().join(format!("peeso_dictionary_adult_{}", std::process::id()));
        let note = format!("{ADULT}blick\ta thing used in a blicking way");
        std::fs::write(&path, to_text("Test Dictionary (CC0 1.0)", &["a note", &note], vec![sense("blick", "noun", "a thing used in a blicking way")])).unwrap();
        let d = Dictionary::open(&path).unwrap();
        assert!(d.says_adult("“Blick” means: A thing used in a blicking way."));
        assert!(!d.says_adult("A thing used in a blicking way."), "not without the word");
        assert!(!d.says_adult("A blick is a bird."));
        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn finds_every_word_and_its_forms() {
        let path = std::env::temp_dir().join(format!("peeso_dictionary_{}", std::process::id()));
        let words = ["blick", "blicket", "dax", "wug", "wug bird", "zorb"];
        let mut all: Vec<Sense> = words.iter().rev().map(|w| sense(w, "noun", &format!("a kind of {w}"))).collect();
        all.push(sense("WUG", "noun", "second"));
        all.push(sense("glorping", "adj", "own entry"));
        all.push(sense("glorp", "verb", "to glorp"));
        std::fs::write(&path, to_text("Test Dictionary (CC0 1.0)", &["a note"], all)).unwrap();
        let d = Dictionary::open(&path).unwrap();
        assert_eq!(d.credit, "Test Dictionary (CC0 1.0)");
        for w in words {
            assert_eq!(d.senses(w)[0].definition, format!("a kind of {w}"));
        }
        assert_eq!(d.senses("wug").iter().map(|s| s.definition.as_str()).collect::<Vec<_>>(), ["a kind of wug", "second"]);
        assert_eq!(d.senses("wug")[1].word, "WUG");
        assert_eq!(d.senses("Wugs").len(), 2);
        assert_eq!((d.senses("glorping")[0].pos.as_str(), d.senses("glorped")[0].pos.as_str()), ("adj", "verb"));
        for w in ["", "a", "wu", "wugg", "zzz", "#credit"] {
            assert!(d.senses(w).is_empty(), "{w}");
        }
        std::fs::write(&path, "word\tnoun\t0\tx\n").unwrap();
        assert!(Dictionary::open(&path).is_err());
        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn a_definition_that_calls_the_word_offensive_is_left_out() {
        for d in ["(ethnic slur) a person from there", "offensive term for a fool", "a disparaging name for a wug", "(slang) a fool"] {
            assert!(says_hidden(d), "{d}");
        }
        for d in ["offensive to the mind", "a bird", "a word that names a thing", "characters used in slang"] {
            assert!(!says_hidden(d), "{d}");
        }
    }

    #[test]
    fn a_long_definition_ends_at_a_whole_part() {
        let long = format!("{}; {}", "a".repeat(150), "b".repeat(150));
        assert_eq!(shorten(&long), "a".repeat(150));
        assert_eq!(shorten("short; one"), "short; one");
    }
}
