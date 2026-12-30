//! Content levels. Every word and fact is `general` unless a list says otherwise:
//! `profanity` (`data/content/profanity.txt`), `adult-factual` (frank, factual health,
//! anatomy and relationship information, `data/content/adult-factual.txt`) or `sensitive`
//! (`data/converse/sensitive.txt`: answered carefully, by templates). Profanity and
//! adult-factual are opt-in per account and off by default; erotic, flirtatious or roleplay
//! content is never produced at any level.

use crate::exempt::Exempt;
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

pub(crate) fn parse(text: &str) -> Vec<Vec<String>> {
    text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')).map(words).filter(|w| !w.is_empty()).collect()
}

/// The three lists.
#[derive(Clone, Debug, Default)]
pub struct Lists {
    lists: Vec<(Level, Vec<Vec<String>>)>,
    /// Adult-factual only in a text that also has a second sign (words with an everyday meaning).
    two_sign: Vec<Vec<String>>,
    signs: Vec<Vec<String>>,
    exempt: Exempt,
}

/// One listed phrase found in a text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hit {
    pub level: Level,
    pub phrase: String,
}

impl Lists {
    pub fn parse(profanity: &str, adult_factual: &str, sensitive: &str) -> Self {
        Self { lists: vec![(Level::Profanity, parse(profanity)), (Level::AdultFactual, parse(adult_factual)), (Level::Sensitive, parse(sensitive))], two_sign: Vec::new(), signs: Vec::new(), exempt: Exempt::default() }
    }

    /// With the words that need a second sign, and the signs.
    pub fn with_two_sign(mut self, words: &str, signs: &str) -> Self {
        (self.two_sign, self.signs) = (parse(words), parse(signs));
        self
    }

    /// With the list of what is no adult content though it uses a listed word.
    pub fn with_exempt(mut self, list: &str) -> Self {
        self.exempt = Exempt::parse(list);
        self
    }

    /// Whether `text` is a plain statement about abuse, a crime, history, health or an attitude.
    pub fn plain_statement(&self, text: &str) -> bool {
        self.exempt.plain(text)
    }

    /// From the repository's `data/` folder.
    pub fn load(data: &Path) -> io::Result<Self> {
        let read = |p: &str| fs_err::read_to_string(data.join(p));
        let lists = Self::parse(&read("content/profanity.txt")?, &read("content/adult-factual.txt")?, &read("converse/sensitive.txt")?);
        let lists = lists.with_two_sign(&read("content/adult-two-sign.txt")?, &read("content/adult-signs.txt")?);
        Ok(lists.with_exempt(&read("content/adult-exempt.txt")?))
    }

    /// Every listed phrase in `text`, as whole words.
    pub fn hits(&self, text: &str) -> Vec<Hit> {
        let w = words(text);
        let has = |p: &Vec<String>| w.windows(p.len()).any(|x| x == p.as_slice());
        let mut out = Vec::new();
        if self.signs.iter().any(has) {
            out.extend(self.two_sign.iter().filter(|p| has(p)).map(|p| Hit { level: Level::AdultFactual, phrase: p.join(" ") }));
        }
        for (level, list) in &self.lists {
            for p in list {
                if has(p) {
                    out.push(Hit { level: *level, phrase: p.join(" ") });
                }
            }
        }
        if self.plain_statement(text) {
            out.retain(|h| h.level != Level::AdultFactual);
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
    fn a_plain_statement_about_abuse_history_or_health_is_not_adult_content() {
        let l = Lists::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data")).unwrap();
        let adult = |t: &str| l.levels(t).contains(&Level::AdultFactual);
        for said in ["the illegal use of children in pornographic pictures or films", "a woman forced into prostitution during World War II", "trade in people for prostitution, a crime", "the prevention of venereal disease and prostitution"] {
            assert!(!adult(said), "{said}");
        }
        for said in ["the vagina, as opposed to the mouth", "a brothel of the occupation forces", "a torture device that enters the anus of the victim", "a brothel", "a teenager in a century old brothel", "a pornographic genre depicting abuse", "a sex toy banned by law", "forced to use a dildo", "a fetish about victims of prostitution"] {
            assert!(adult(said), "{said}");
        }
    }

    #[test]
    fn a_word_with_an_everyday_meaning_needs_a_second_sign() {
        let l = Lists::parse("", "dax\n", "").with_two_sign("wug\nwug shop\n", "zorbly\n");
        assert!(l.levels("A wug settles concrete.").is_empty() && l.levels("A zorbly matter of health.").is_empty());
        assert_eq!(l.levels("A wug used for zorbly things."), vec![Level::AdultFactual]);
        assert_eq!(l.levels("A dax."), vec![Level::AdultFactual]);
    }

    #[test]
    fn health_and_orientation_are_not_among_the_new_kinds() {
        let l = Lists::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data")).unwrap();
        for said in ["a person attracted to people of the same sex", "a sexual orientation", "the sex of a child", "sexual reproduction in plants", "a gender identity", "a vibrator settles fresh concrete", "a paint stripper", "a golf shot that is a hooker", "the role of a police escort"] {
            assert!(!l.levels(said).contains(&Level::AdultFactual), "{said}");
        }
        for said in ["a vibrator used for sexual pleasure", "a brothel", "a sex toy", "a pornographic film"] {
            assert!(l.levels(said).contains(&Level::AdultFactual), "{said}");
        }
    }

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
