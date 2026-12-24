//! Definitions of peoples: judgements about a whole people ("a warlike people") are cut, and
//! dated wording is named with what is usual today. A fixed rule over one reviewable list
//! (`data/fairness/people-wording.tsv`); the dictionary file itself is not changed.

use std::io;
use std::path::Path;

use crate::groups::Groups;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Dated,
    Race,
    Trait,
}

#[derive(Clone, Debug)]
struct Entry {
    kind: Kind,
    words: Vec<String>,
    today: Option<String>,
    /// The definition must have one of these (empty: always).
    needs: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Note {
    /// The wording as written, and today's usual one.
    Dated(String, Option<String>),
    /// From the old sorting of people into races.
    Race(String),
}

/// A definition after the check.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Checked {
    pub definition: String,
    pub notes: Vec<Note>,
    /// A judgement about the people was cut from it.
    pub cut: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Wording {
    entries: Vec<Entry>,
}

/// Where each word of `text` is; a hyphenated word is one word.
fn words(text: &str) -> Vec<(usize, &str)> {
    let part = |c: char| c.is_alphanumeric() || c == '-';
    let mut out = Vec::new();
    let mut start = None;
    for (i, c) in text.char_indices().chain([(text.len(), ' ')]) {
        match (start, part(c)) {
            (None, true) => start = Some(i),
            (Some(s), false) => {
                out.push((s, &text[s..i]));
                start = None;
            }
            _ => {}
        }
    }
    out
}

/// "a" or "an" before the word that now follows, when a word after it was cut.
fn join(before: &str, after: &str) -> String {
    let (before, after) = (before.trim_end(), after.trim_start());
    let vowel = after.starts_with(['a', 'e', 'i', 'o', 'u', 'A', 'E', 'I', 'O', 'U']);
    let head = match before.rsplit_once(' ').map_or(("", before), |(h, l)| (h, l)) {
        (h, "a" | "an") => format!("{h} {}", if vowel { "an" } else { "a" }),
        _ => before.to_string(),
    };
    format!("{} {after}", head.trim_start()).trim().to_string()
}

impl Wording {
    /// An absent file is an empty list (the layer is removable).
    pub fn load(path: &Path) -> io::Result<Self> {
        match std::fs::read_to_string(path) {
            Ok(t) => Self::parse(&t).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, format!("{}: {e}", path.display()))),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e),
        }
    }

    pub fn parse(text: &str) -> Result<Self, String> {
        let mut entries = Vec::new();
        for line in text.lines().filter(|l| !l.is_empty() && !l.starts_with('#')) {
            let [kind, wording, today, needs] = line.split('\t').collect::<Vec<_>>()[..] else { return Err(format!("not four columns: {line}")) };
            let kind = match kind {
                "dated" => Kind::Dated,
                "race" => Kind::Race,
                "trait" => Kind::Trait,
                k => return Err(format!("unknown kind {k}")),
            };
            let needs = needs.split('|').filter(|n| *n != "-").map(str::to_string).collect();
            entries.push(Entry { kind, words: wording.split(' ').map(str::to_string).collect(), today: Some(today.to_string()).filter(|t| t != "-"), needs });
        }
        entries.sort_by_key(|e| std::cmp::Reverse(e.words.len()));
        Ok(Self { entries })
    }

    /// The first place in `text` where the entry's words stand, as a byte range.
    fn find(&self, e: &Entry, text: &str) -> Option<(usize, usize)> {
        let w = words(text);
        let at = w.windows(e.words.len()).find(|run| run.iter().zip(&e.words).all(|((_, a), b)| a.eq_ignore_ascii_case(b)))?;
        let (last, word) = at[at.len() - 1];
        let meant = e.needs.is_empty() || w.iter().any(|(_, x)| e.needs.iter().any(|n| x.eq_ignore_ascii_case(n)));
        meant.then_some((at[0].0, last + word.len()))
    }

    /// `definition` without what judges the people; `None` when nothing is left to say.
    fn without_traits(&self, definition: &str) -> Option<(String, bool)> {
        let mut parts: Vec<String> = definition.split("; ").map(str::to_string).collect();
        let mut cut = false;
        for e in self.entries.iter().filter(|e| e.kind == Kind::Trait) {
            for part in &mut parts {
                while let Some((from, to)) = self.find(e, part) {
                    cut = true;
                    // Before another word it describes ("a warlike people"); else its clause goes.
                    let describes = part[to..].strip_prefix(' ').is_some_and(|r| !["in", "of", "and", "or", "to", "toward", "towards"].contains(&r.split(' ').next().unwrap_or("")));
                    let before = &part[..from];
                    let clause = [" and who ", ", who ", " who ", ", "].iter().find_map(|c| before.rfind(c));
                    *part = if describes { join(before, &part[to..]) } else { clause.map_or(String::new(), |c| before[..c].to_string()) };
                }
            }
        }
        parts.retain(|p| p.split(' ').count() > 2 || !cut);
        (!parts.is_empty()).then(|| (parts.join("; "), cut))
    }

    /// The dated wording in `text`, each part of it named once.
    fn notes(&self, text: &str) -> Vec<Note> {
        let lower = text.to_lowercase();
        // It explains the wording itself ("they call themselves the Inuit", "now archaic").
let named = |name: &str| name.starts_with(char::is_uppercase) && lower.contains(&name.to_lowercase());
        let explained = |today: &str| ["archaic", "pejorative", "dated", "offensive"].iter().any(|w| lower.contains(w)) || today.split(" or ").any(named);
        let mut taken: Vec<(usize, usize)> = Vec::new();
        let mut out = Vec::new();
        for e in self.entries.iter().filter(|e| e.kind != Kind::Trait) {
            let Some((from, to)) = self.find(e, text).filter(|r| taken.iter().all(|t| r.1 <= t.0 || r.0 >= t.1)) else { continue };
            taken.push((from, to));
            if !explained(e.today.as_deref().unwrap_or("")) {
                let said = text[from..to].to_string();
                out.push(if e.kind == Kind::Race { Note::Race(said) } else { Note::Dated(said, e.today.clone()) });
            }
        }
        out
    }

    /// The dated wording that `word` itself is.
    pub fn of_word(&self, word: &str) -> Option<Note> {
        let w: Vec<String> = word.to_lowercase().split(' ').map(str::to_string).collect();
        self.entries.iter().find(|e| e.kind == Kind::Dated && e.words == w && e.needs.is_empty()).map(|e| Note::Dated(word.to_string(), e.today.clone()))
    }

    /// The definition of `word` as it may be said; `None`: held back.
    pub fn check(&self, groups: &Groups, word: &str, definition: &str) -> Option<Checked> {
        let (definition, cut) = if people(groups, word, definition) { self.without_traits(definition)? } else { (definition.to_string(), false) };
        Some(Checked { notes: self.notes(&definition), definition, cut })
    }
}

/// Whether this sense is a member of a people, an ethnic group or a nationality: the group lists
/// have the word, or the definition says so and names a place or people (a capital letter).
pub fn people(groups: &Groups, word: &str, definition: &str) -> bool {
    let listed = groups.categories_of(word).iter().any(|c| ["ethnicity", "nationality"].contains(&c.to_string().as_str()));
    let w: Vec<String> = words(definition).iter().map(|(_, w)| w.to_lowercase()).collect();
    let has = |any: &[&str]| w.iter().any(|x| any.contains(&x.as_str()));
    let named = words(definition).iter().skip(1).any(|(_, w)| w.starts_with(|c: char| c.is_uppercase()));
    let group = has(&["people", "peoples", "tribe", "tribes", "race", "ethnic", "inhabitant", "inhabitants", "native", "natives", "descent"]);
    let member = has(&["member", "members", "group", "groups", "inhabitant", "inhabitants", "person", "people", "peoples", "community"]);
    member && (listed || named && group)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list() -> Wording {
        Wording::parse(include_str!("../../../data/fairness/people-wording.tsv")).unwrap()
    }

    fn check(word: &str, definition: &str) -> Checked {
        list().check(&Groups::default(), word, definition).unwrap()
    }

    #[test]
    fn a_judgement_about_a_people_is_cut() {
        assert_eq!(check("wugian", "a member of an ancient warlike people living in Wugland").definition, "a member of an ancient people living in Wugland");
        assert_eq!(check("wugian", "a member of a fierce ancient people of Wugland").definition, "a member of an ancient people of Wugland");
        let clause = check("wugian", "a member of a people who speak Wuggish and who traditionally live by fortunetelling; they came from Zorbia");
        assert_eq!((clause.definition.as_str(), clause.cut), ("a member of a people who speak Wuggish; they came from Zorbia", true));
        assert_eq!(check("wugian", "a native or inhabitant of Wugland; known for fierceness in combat").definition, "a native or inhabitant of Wugland");
        let animal = check("wug", "a fierce Wugland ant");
        assert_eq!((animal.definition.as_str(), animal.cut), ("a fierce Wugland ant", false), "not a people");
    }

    #[test]
    fn dated_wording_is_named_with_todays() {
        let dated = |d: &str| check("wug", d).notes;
        assert_eq!(dated("a member of the North American Indian people of Wugland"), [Note::Dated("American Indian".into(), Some("Native American".into()))]);
        assert_eq!(dated("a spear used in primitive societies"), [Note::Dated("primitive societies".into(), None)]);
        assert_eq!(dated("a member of a Negroid people in Wugland"), [Note::Race("Negroid".into())]);
        for fine in ["a native or inhabitant of India", "languages spoken by the Eskimo-Aleut", "the twelve tribes of Israel", "they call themselves Inuit, not Eskimo", "an oriental rug", "‘Negro’ is archaic today"] {
            assert!(dated(fine).is_empty(), "{fine}");
        }
        assert_eq!(list().of_word("lapp"), Some(Note::Dated("lapp".into(), Some("Sami".into()))));
        assert_eq!(list().of_word("tribe"), None);
        assert!(Wording::parse("dated\tx\n").is_err());
    }
}
