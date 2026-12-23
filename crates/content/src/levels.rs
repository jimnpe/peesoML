//! Content levels. Every word and fact is `general` unless a list says otherwise:
//! `profanity` (`data/content/profanity.txt`), `adult-factual` (frank, factual health,
//! anatomy and relationship information, `data/content/adult-factual.txt`) or `sensitive`
//! (`data/converse/sensitive.txt`: answered carefully, by templates). Profanity and
//! adult-factual are opt-in per account and off by default; erotic, flirtatious or roleplay
//! content is never produced at any level.

use std::io;
use std::path::Path;

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Level {
    General,
    Profanity,
    AdultFactual,
    Sensitive,
}

impl Level {
    pub fn name(self) -> &'static str {
        match self {
            Level::General => "general",
            Level::Profanity => "profanity",
            Level::AdultFactual => "adult-factual",
            Level::Sensitive => "sensitive",
        }
    }
}

/// Lower-case words, split like the lists are (letters, digits, `-` and `'` kept inside).
pub fn words(text: &str) -> Vec<String> {
    text.to_lowercase().split(|c: char| !c.is_alphanumeric() && c != '-' && c != '\'').filter(|w| !w.is_empty()).map(str::to_string).collect()
}

fn parse(text: &str) -> Vec<Vec<String>> {
    text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')).map(words).filter(|w| !w.is_empty()).collect()
}

/// The three lists.
#[derive(Clone, Debug, Default)]
pub struct Lists {
    lists: Vec<(Level, Vec<Vec<String>>)>,
}

/// One listed phrase found in a text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hit {
    pub level: Level,
    pub phrase: String,
}

impl Lists {
    pub fn parse(profanity: &str, adult_factual: &str, sensitive: &str) -> Self {
        Self { lists: vec![(Level::Profanity, parse(profanity)), (Level::AdultFactual, parse(adult_factual)), (Level::Sensitive, parse(sensitive))] }
    }

    /// From the repository's `data/` folder.
    pub fn load(data: &Path) -> io::Result<Self> {
        let read = |p: &str| std::fs::read_to_string(data.join(p));
        Ok(Self::parse(&read("content/profanity.txt")?, &read("content/adult-factual.txt")?, &read("converse/sensitive.txt")?))
    }

    /// Every listed phrase in `text`, as whole words.
    pub fn hits(&self, text: &str) -> Vec<Hit> {
        let w = words(text);
        let mut out = Vec::new();
        for (level, list) in &self.lists {
            for p in list {
                if w.windows(p.len()).any(|x| x == p.as_slice()) {
                    out.push(Hit { level: *level, phrase: p.join(" ") });
                }
            }
        }
        out
    }

    /// The levels of `text` (empty means general).
    pub fn levels(&self, text: &str) -> Vec<Level> {
        let mut v: Vec<Level> = self.hits(text).into_iter().map(|h| h.level).collect();
        v.dedup();
        v
    }
}

/// What one account on one device may see. General and sensitive (careful templates) always;
/// profanity and adult-factual only when switched on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Allowance {
    #[serde(default)]
    pub profanity: bool,
    #[serde(default)]
    pub adult_factual: bool,
}

impl Allowance {
    pub fn allows(&self, level: Level) -> bool {
        match level {
            Level::General | Level::Sensitive => true,
            Level::Profanity => self.profanity,
            Level::AdultFactual => self.adult_factual,
        }
    }

    pub fn allows_all(&self, levels: &[Level]) -> bool {
        levels.iter().all(|l| self.allows(*l))
    }

    /// Both must allow it (an account on a device).
    pub fn and(self, other: Self) -> Self {
        Self { profanity: self.profanity && other.profanity, adult_factual: self.adult_factual && other.adult_factual }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tags_whole_words_and_phrases() {
        let l = Lists::parse("shit\nas fuck\n", "penis\n", "suicide\n");
        assert_eq!(l.levels("Water is wet."), Vec::<Level>::new());
        assert_eq!(l.levels("It is cold as fuck."), vec![Level::Profanity]);
        assert_eq!(l.levels("The penis is an organ."), vec![Level::AdultFactual]);
        assert!(l.levels("fuck").is_empty() && l.levels("shitake").is_empty());
        let none = Allowance::default();
        assert!(none.allows(Level::General) && none.allows(Level::Sensitive) && !none.allows(Level::Profanity) && !none.allows(Level::AdultFactual));
        let all = Allowance { profanity: true, adult_factual: true };
        assert_eq!(all.and(none), none);
    }
}
