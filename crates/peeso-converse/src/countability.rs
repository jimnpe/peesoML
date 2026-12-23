//! What the dictionary says about counting a word: Wiktionary's English noun headers
//! (`{{en-noun|-}}` uncountable, `{{en-noun|~}}` both, `{{en-noun|p}}` plural only, `{{head|en|noun
//! form}}` a plural form) and
//! whether its first English part of speech is an adjective or a verb. Read once from the
//! dump (through `bzcat`) into `countability.tsv`; only lower-case one-word titles are kept.

use std::collections::HashMap;
use std::fs;
use std::io::{self, BufRead, BufReader};
use std::path::Path;
use std::process::{Command, Stdio};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Count {
    /// Counted: "a cat".
    Count,
    /// Uncountable (or usually so): "equipment", "makeup".
    Mass,
    /// Both senses: the usage counts decide.
    Both,
    /// Plural only: "bleachers", "scissors".
    Plural,
    /// First an adjective ("cold", "evil"): no article when used as a noun.
    Adjective,
    /// First a verb ("go", "eat"): a phrase it opens is an action, not a thing.
    Verb,
}

impl Count {
    pub fn name(self) -> &'static str {
        match self {
            Count::Count => "count",
            Count::Mass => "mass",
            Count::Both => "both",
            Count::Plural => "plural",
            Count::Adjective => "adjective",
            Count::Verb => "verb",
        }
    }

    fn parse(s: &str) -> Option<Self> {
        [Count::Count, Count::Mass, Count::Both, Count::Plural, Count::Adjective, Count::Verb].into_iter().find(|c| c.name() == s)
    }
}

pub type Dictionary = HashMap<String, Count>;

/// Words that follow the verb of an action phrase ("going to party", "getting off work").
const PHRASE_LINKS: [&str; 14] = ["to", "off", "on", "up", "out", "in", "into", "with", "for", "at", "from", "over", "away", "down"];

/// Whether the dictionary says `name` takes no "a"/"an" (`Some(true)`), takes one
/// (`Some(false)`), or does not say (`None`). None for a mass noun, a plural-only noun, an
/// adjective used as a noun ("evil") or an action phrase ("going to party", "eating food");
/// one for a counted noun ("a running shoe": its first word is not a verb said as one).
/// Whether the dictionary lists `w` as plural. A field name in "-ics" ("physics") is often
/// also the plural form of an old noun ("physic"), so the dictionary's word there is ignored.
pub fn plural(d: &Dictionary, w: &str) -> bool {
    d.get(w) == Some(&Count::Plural) && !w.ends_with("ics")
}

/// "meet" → "meeting", "make" → "making", "die" → "dying", "get" → "getting".
pub fn gerund(w: &str) -> String {
    let vowel = |c: char| "aeiou".contains(c);
    let c: Vec<char> = w.chars().collect();
    let n = c.len();
    let stem = |k: usize| c[..n - k].iter().collect::<String>();
    if n >= 2 && w.ends_with("ie") {
        return format!("{}ying", stem(2));
    }
    if n >= 3 && w.ends_with('e') && !w.ends_with("ee") && !w.ends_with("oe") && !w.ends_with("ye") {
        return format!("{}ing", stem(1));
    }
    // One vowel then one consonant at the end of a one-syllable word: double it.
    let groups = c.windows(2).filter(|p| !vowel(p[0]) && vowel(p[1])).count() + usize::from(c.first().is_some_and(|x| vowel(*x)));
    if n >= 3 && groups == 1 && !vowel(c[n - 1]) && vowel(c[n - 2]) && !vowel(c[n - 3]) && !"wxy".contains(c[n - 1]) {
        return format!("{w}{}ing", c[n - 1]);
    }
    format!("{w}ing")
}

/// The name as an action phrase where it is said as a thing ("used for meeting new people",
/// "can cause getting tired"): a name whose first word the dictionary lists first as a verb.
pub fn verbal(d: &Dictionary, name: &str) -> Option<String> {
    let (first, rest) = name.split_once(' ').map_or((name, ""), |(a, b)| (a, b));
    if d.get(first) != Some(&Count::Verb) || first.ends_with("ing") || matches!(first, "be" | "can" | "will" | "must" | "should" | "may") {
        return None;
    }
    Some(if rest.is_empty() { gerund(first) } else { format!("{} {rest}", gerund(first)) })
}

/// Whether the head of `name` is counted in one sense and not in another.
pub fn both(d: &Dictionary, name: &str) -> bool {
    d.get(name.rsplit(' ').next().unwrap_or(name)) == Some(&Count::Both)
}

/// A word counted in one sense and not in another ("language") whose regular plural is
/// written at least `usage::MIN_SEEN` times ("languages"; never "insanities"): what something
/// is a kind of takes "a"/"an" then ("Malayalam is a language").
pub fn counted_sense(d: &Dictionary, usage: &crate::usage::Usage, name: &str) -> bool {
    let head = name.rsplit(' ').next().unwrap_or(name);
    both(d, name) && usage.get(&crate::required::plural(head)).is_some_and(|u| u.0 >= crate::usage::MIN_SEEN)
}

/// The dictionary as chat needs it beside the name table: the uncounted classes, and "both"
/// only for words with a counted sense in use (the rest are written "mass").
pub fn shipped(d: &Dictionary, usage: &crate::usage::Usage) -> Dictionary {
    let keep = |w: &str, c: Count| match c {
        Count::Count => None,
        Count::Both if !counted_sense(d, usage, w) => Some(Count::Mass),
        c => Some(c),
    };
    d.iter().filter_map(|(w, c)| Some((w.clone(), keep(w, *c)?))).collect()
}

pub fn bare(d: &Dictionary, name: &str) -> Option<bool> {
    let words: Vec<&str> = name.split(' ').collect();
    let (first, head) = (words[0], words[words.len() - 1]);
    if let Some(second) = words.get(1) {
        let verb = d.get(first) == Some(&Count::Verb);
        let gerund = first.ends_with("ing") && d.get(first) != Some(&Count::Count);
        if (verb || gerund) && PHRASE_LINKS.contains(second) || verb && words.len() > 1 && d.get(head) != Some(&Count::Count) {
            return Some(true);
        }
    }
    match d.get(head)? {
        Count::Plural if head.ends_with("ics") => None,
        Count::Mass | Count::Plural => Some(true),
        Count::Adjective if words.len() == 1 => Some(true),
        Count::Count => Some(false),
        _ => None,
    }
}

/// The class of one English section: its first noun header, unless an adjective or verb
/// header comes first.
pub fn classify(english: &str) -> Option<Count> {
    for line in english.lines() {
        let l = line.trim();
        if l.starts_with("===") {
            let h = l.trim_matches('=').trim();
            if h == "Adjective" {
                return Some(Count::Adjective);
            }
            if h == "Verb" {
                return Some(Count::Verb);
            }
            continue;
        }
        // Plural only ("scissors"), or a plural form of another noun ("bleachers").
        if l.starts_with("{{en-plural noun") || l.starts_with("{{head|en|noun form") || l.starts_with("{{head|en|noun plural form") {
            return Some(Count::Plural);
        }
        if let Some(rest) = l.strip_prefix("{{en-noun") {
            let args: Vec<&str> = rest.trim_end_matches("}}").split('|').skip(1).filter(|a| !a.contains('=')).collect();
            return match args.first().map(|a| a.trim()) {
                Some("-") => Some(Count::Mass),
                Some("~") => Some(Count::Both),
                Some("p") => Some(Count::Plural),
                Some("!" | "?") => None,
                _ => Some(Count::Count),
            };
        }
    }
    None
}

/// Reads the Wiktionary dump.
pub fn extract(path: &Path) -> io::Result<Dictionary> {
    let mut child = Command::new("bzcat").arg(path).stdout(Stdio::piped()).spawn()?;
    let stdout = child.stdout.take().ok_or_else(|| io::Error::other("bzcat: no stdout"))?;
    let mut d = Dictionary::new();
    let (mut title, mut english, mut inside) = (String::new(), String::new(), false);
    let mut line = String::new();
    let mut r = BufReader::new(stdout);
    while r.read_line(&mut line)? > 0 {
        let l = line.trim_start();
        if let Some(t) = l.strip_prefix("<title>") {
            title = t.trim_end().trim_end_matches("</title>").to_string();
            english.clear();
            inside = false;
        } else if l.starts_with("==English==") || l.contains(">==English==") {
            inside = true;
        } else if inside && (l.starts_with("==") && !l.starts_with("===") || l.contains("</text>")) {
            inside = false;
        } else if inside {
            english.push_str(l);
        }
        let done = !inside && !english.is_empty();
        if done {
            if let Some(c) = classify(&english).filter(|_| !title.is_empty() && title.chars().all(|c| c.is_ascii_lowercase() || c == '-')) {
                d.insert(title.clone(), c);
            }
            english.clear();
        }
        line.clear();
    }
    child.wait()?;
    Ok(d)
}

/// The table, or (`uncounted`) all but the plainly counted words, which is all chat needs
/// beside the name table.
pub fn to_tsv(d: &Dictionary) -> String {
    tsv(d, false)
}

pub fn tsv(d: &Dictionary, uncounted: bool) -> String {
    let mut rows: Vec<String> = d.iter().filter(|(_, c)| !uncounted || **c != Count::Count).map(|(w, c)| format!("{w}\t{}\n", c.name())).collect();
    rows.sort();
    rows.concat()
}

pub fn load(path: &Path) -> io::Result<Dictionary> {
    Ok(fs::read_to_string(path)?.lines().filter_map(|l| l.split_once('\t')).filter_map(|(w, c)| Some((w.to_string(), Count::parse(c)?))).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn headers() {
        assert_eq!(classify("===Noun===\n{{en-noun|-}}\n"), Some(Count::Mass));
        assert_eq!(classify("===Noun===\n{{en-noun|~}}\n"), Some(Count::Both));
        assert_eq!(classify("===Noun===\n{{en-noun}}\n"), Some(Count::Count));
        assert_eq!(classify("===Noun===\n{{en-plural noun}}\n"), Some(Count::Plural));
        assert_eq!(classify("===Noun===\n{{en-noun|p|attr=scissor}}\n"), Some(Count::Plural));
        assert_eq!(classify("===Noun===\n{{head|en|noun form}}\n"), Some(Count::Plural));
        assert_eq!(classify("===Adjective===\n{{en-adj}}\n===Noun===\n{{en-noun}}\n"), Some(Count::Adjective));
        let d: Dictionary = [("equipment", Count::Mass), ("bleachers", Count::Plural), ("evil", Count::Adjective), ("going", Count::Verb), ("party", Count::Count), ("shoe", Count::Count), ("running", Count::Verb), ("religion", Count::Both), ("makeup", Count::Mass), ("eat", Count::Verb), ("food", Count::Mass)].into_iter().map(|(w, c)| (w.to_string(), c)).collect();
        assert_eq!(bare(&d, "equipment"), Some(true));
        assert_eq!(bare(&d, "bleachers"), Some(true));
        assert_eq!(bare(&d, "evil"), Some(true));
        assert_eq!(bare(&d, "going to party"), Some(true));
        assert_eq!(bare(&d, "eat food"), Some(true));
        assert_eq!(bare(&d, "eye makeup"), Some(true));
        assert_eq!(bare(&d, "running shoe"), Some(false));
        assert_eq!(bare(&d, "party"), Some(false));
        assert_eq!(bare(&d, "religion"), None);
        let g: Vec<String> = ["café", "meet", "make", "die", "get", "visit", "see", "run", "agree", "fix", "play", "swim"].iter().map(|w| gerund(w)).collect();
        assert_eq!(g, ["caféing", "meeting", "making", "dying", "getting", "visiting", "seeing", "running", "agreeing", "fixing", "playing", "swimming"]);
        assert_eq!(verbal(&d, "eat food").as_deref(), Some("eating food"));
        assert_eq!(verbal(&d, "party"), None);
        let d: Dictionary = [("physics".to_string(), Count::Plural)].into_iter().collect();
        assert!(!plural(&d, "physics") && bare(&d, "physics").is_none());
        assert_eq!(classify("===Etymology===\nfrom x\n===Noun===\n{{en-noun|-|head=x}}\n"), Some(Count::Mass));
    }
}
