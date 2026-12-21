//! Grammar for the generated phrasings: "a"/"an" by sound, mass nouns without an article,
//! plural agreement ("Dales are …"), plural objects where a sentence needs them ("both
//! mammals"), and proper nouns written as names ("Paris", no article).
//!
//! Built from WordNet 3.0 (noun and adjective indexes, irregular plurals, capitalised noun
//! lemmas) and from how ConceptNet's writers wrote each concept (articles and capitals).

use std::collections::{HashMap, HashSet};
use std::fs;
use std::io;
use std::path::Path;

use crate::surface::{Articles, article};

#[derive(Clone, Debug, Default)]
pub struct Grammar {
    nouns: HashSet<String>,
    adjectives: HashSet<String>,
    /// Irregular plural → singular, and back.
    singular_of: HashMap<String, String>,
    plural_of: HashMap<String, String>,
    /// Lower-case name → how it is written ("paris" → "Paris", "jerusalem cherry" →
    /// "Jerusalem cherry").
    cased: HashMap<String, String>,
    /// Names of single things (WordNet instances, or written with capitals and never with an
    /// article): no article, no plural.
    proper: HashSet<String>,
    pub articles: Articles,
    /// Simple English Wikipedia usage (mass nouns), when the dump was read.
    pub usage: crate::usage::Usage,
    /// Nouns whose first WordNet sense is a person, animal, artifact, group or place: never
    /// mass nouns.
    countable: HashSet<String>,
    /// The data's name table, when the check should judge kinds by it (`converse-check`).
    pub kinds: Option<crate::names::NameTable>,
}

/// WordNet lexicographer files of things counted one by one: noun.animal, noun.artifact,
/// noun.group, noun.location, noun.person.
const COUNTABLE_LEXFILES: [u32; 5] = [5, 6, 14, 15, 18];

/// Abstract-noun endings that usually take no article ("happiness", "gravity", "swimming").
const MASS_ENDINGS: [&str; 11] = ["ness", "ity", "ism", "ing", "ics", "dom", "hood", "ware", "ment", "tion", "sion"];

/// Endings of the scientific names of families and orders ("Filoviridae", "Rosaceae"): names.
const TAXON_ENDINGS: [&str; 5] = ["idae", "aceae", "ales", "inae", "oidea"];

/// Starts that sound like a consonant although they are spelled with a vowel, and the reverse.
const YOU_SOUND: [&str; 12] = ["uni", "use", "usu", "ura", "ure", "uro", "uti", "eu", "ewe", "one", "once", "ubiq"];
const SILENT_H: [&str; 5] = ["hour", "honest", "honor", "honour", "heir"];

/// The regular (or listed irregular) plural of one word: "country" → "countries".
fn regular_plural(irregular: &HashMap<String, String>, w: &str) -> String {
    if let Some(p) = irregular.get(w) {
        return p.clone();
    }
    if w.ends_with('y') && !["ay", "ey", "oy", "uy"].iter().any(|e| w.ends_with(e)) {
        format!("{}ies", &w[..w.len() - 1])
    } else if ["s", "x", "z", "ch", "sh"].iter().any(|e| w.ends_with(e)) {
        format!("{w}es")
    } else {
        format!("{w}s")
    }
}

fn read_index(path: &Path) -> io::Result<HashSet<String>> {
    Ok(fs::read_to_string(path)?
        .lines()
        .filter(|l| !l.starts_with(' '))
        .filter_map(|l| l.split(' ').next())
        .map(|w| w.replace('_', " "))
        .collect())
}

impl Grammar {
    /// Loads WordNet's `index.noun`, `index.adj`, `noun.exc` and `data.noun` from `dict`.
    pub fn load(dict: &Path, articles: Articles, cased: HashMap<String, String>) -> io::Result<Self> {
        let mut g = Self { nouns: read_index(&dict.join("index.noun"))?, adjectives: read_index(&dict.join("index.adj"))?, articles, ..Self::default() };
        for l in fs::read_to_string(dict.join("noun.exc"))?.lines() {
            if let Some((pl, sg)) = l.split_once(' ') {
                g.singular_of.insert(pl.replace('_', " "), sg.trim().replace('_', " "));
                g.plural_of.entry(sg.trim().replace('_', " ")).or_insert_with(|| pl.replace('_', " "));
            }
        }
        let data = fs::read_to_string(dict.join("data.noun"))?;
        let mut lower_lemmas: HashSet<String> = HashSet::new();
        let mut wn_cased: Vec<(String, String, bool)> = Vec::new();
        let mut lexfile: HashMap<&str, u32> = HashMap::new();
        for l in data.lines().filter(|l| !l.starts_with(' ')) {
            let f: Vec<&str> = l.split(' ').collect();
            if let (Some(off), Some(lex)) = (f.first(), f.get(1).and_then(|x| x.parse().ok())) {
                lexfile.insert(off, lex);
            }
            let n = f.get(3).and_then(|h| usize::from_str_radix(h, 16).ok()).unwrap_or(0);
            let instance = f.contains(&"@i");
            for i in 0..n {
                let Some(w) = f.get(4 + 2 * i) else { break };
                let shown = w.replace('_', " ");
                if w.chars().any(char::is_uppercase) {
                    wn_cased.push((shown.to_lowercase(), shown, instance));
                } else {
                    lower_lemmas.insert(shown);
                }
            }
        }
        // The first (most common) sense of each noun: `lemma pos n_synsets … offsets`.
        for l in fs::read_to_string(dict.join("index.noun"))?.lines().filter(|l| !l.starts_with(' ')) {
            let f: Vec<&str> = l.split(' ').filter(|x| !x.is_empty()).collect();
            let n: usize = f.get(2).and_then(|x| x.parse().ok()).unwrap_or(0);
            let first = f.len().checked_sub(n).and_then(|i| f.get(i));
            if first.and_then(|o| lexfile.get(o)).is_some_and(|x| COUNTABLE_LEXFILES.contains(x)) {
                g.countable.insert(f[0].replace('_', " "));
            }
        }
        // A name WordNet also lists in lower case ("tree", "fish": also surnames) is not one.
        for (low, shown, instance) in wn_cased.into_iter().filter(|(low, _, _)| !lower_lemmas.contains(low)) {
            if instance {
                g.proper.insert(low.clone());
            }
            g.cased.entry(low).or_insert(shown);
        }
        // Writers' capitals win over WordNet's where both know the name; a capitalised name
        // nobody wrote with an article is a proper noun.
        for (low, shown) in cased {
            if article(&g.articles, &low).is_none_or(|a| a.is_empty()) && TAXON_ENDINGS.iter().any(|e| low.ends_with(e)) {
                g.proper.insert(low.clone());
            }
            if article(&g.articles, &low).is_none_or(|a| a.is_empty()) && !g.nouns.contains(&low) {
                g.proper.insert(low.clone());
            }
            g.cased.insert(low, shown);
        }
        Ok(g)
    }

    /// A grammar that knows only articles (tests, and when WordNet is missing).
    pub fn from_articles(articles: Articles) -> Self {
        Self { articles, ..Self::default() }
    }

    fn head(name: &str) -> &str {
        name.rsplit(' ').next().unwrap_or(name)
    }

    /// Whether the concept is written as a name.
    pub fn is_proper(&self, name: &str) -> bool {
        self.proper.contains(name)
    }

    /// Whether WordNet has the word as a lower-case noun or adjective.
    pub fn is_word(&self, w: &str) -> bool {
        self.nouns.contains(w) || self.adjectives.contains(w)
    }

    /// What writers' usage says (the article table only): `Some(true)` for a word written
    /// without an article, `Some(false)` for one written with "a"/"an".
    pub fn mass_evidence(&self, name: &str) -> Option<bool> {
        article(&self.articles, name).map(|a| a.is_empty())
    }

    /// The concept as it should be written ("paris" → "Paris"; else each word's own capital:
    /// "czech ice hockey forward" → "Czech ice hockey forward"). Same rule as
    /// [`crate::names::NameTable::shown`].
    pub fn shown(&self, name: &str) -> String {
        if let Some(s) = self.cased.get(name) {
            return s.clone();
        }
        if !name.contains(' ') {
            return name.to_string();
        }
        name.split(' ').map(|w| self.cased.get(w).filter(|s| s.contains(char::is_uppercase)).cloned().unwrap_or_else(|| w.to_string())).collect::<Vec<_>>().join(" ")
    }

    /// The name table for run time: written forms, names, and the mass nouns among `heads`
    /// and among the words Wikipedia shows often enough.
    pub fn table<'a>(&'a self, heads: impl Iterator<Item = &'a str>) -> crate::names::NameTable {
        let mut t = crate::names::NameTable::default();
        for (low, shown) in &self.cased {
            t.insert_shown(low, shown);
        }
        for p in &self.proper {
            t.insert_kind(p, crate::names::PROPER);
        }
        let words = self.usage.iter().filter(|(_, (n, _))| *n >= crate::usage::MIN_SEEN).map(|(w, _)| w.as_str());
        for w in heads.chain(words) {
            if !w.contains(' ') && !self.is_proper(w) && self.is_mass(w) {
                t.insert_kind(w, crate::names::MASS);
            }
        }
        t
    }

    /// Whether `name` is a plural noun ("dales", "geese", "students").
    pub fn is_plural(&self, name: &str) -> bool {
        // "playing games" is one activity.
        if name.contains(' ') && name.split(' ').next().is_some_and(|w| w.ends_with("ing")) {
            return false;
        }
        let head = Self::head(name);
        if self.singular_of.contains_key(head) {
            return true;
        }
        if self.is_proper(name) || !head.ends_with('s') || head.ends_with("ss") || head.ends_with("us") || head.ends_with("is") {
            return false;
        }
        let stems = [head.strip_suffix("ies").map(|s| format!("{s}y")), head.strip_suffix("es").map(str::to_string), head.strip_suffix('s').map(str::to_string)];
        // A plural form whose singular is a noun, and that is not a noun lemma itself ("news").
        !self.nouns.contains(head) && stems.iter().flatten().any(|s| self.nouns.contains(s))
    }

    /// The plural of a count noun phrase (its last word changes).
    pub fn plural(&self, name: &str) -> String {
        if self.is_plural(name) || self.is_proper(name) || self.is_mass(name) {
            return self.shown(name);
        }
        let head = Self::head(name);
        let pre = &name[..name.len() - head.len()];
        let p = if let Some(p) = self.plural_of.get(head) {
            p.clone()
        } else if head.ends_with('y') && !["ay", "ey", "oy", "uy"].iter().any(|e| head.ends_with(e)) {
            format!("{}ies", &head[..head.len() - 1])
        } else if ["s", "x", "z", "ch", "sh"].iter().any(|e| head.ends_with(e)) {
            format!("{head}es")
        } else {
            format!("{head}s")
        };
        format!("{pre}{p}")
    }

    /// A noun with no article in the singular: writers wrote it bare, or (with too little to
    /// tell) its last word was, or it looks abstract or is only an adjective.
    ///
    /// Wikipedia usage of the head word decides when there is enough of it (`usage::mass`);
    /// otherwise a word writers did put "a"/"an" before is countable, and the rest are mass
    /// only when they look abstract or are only adjectives. (ConceptNet's sentences leave the
    /// article out of most names, so a bare count says nothing: "tumor" 19 bare, 0 "a".)
    pub fn is_mass(&self, name: &str) -> bool {
        let head = Self::head(name);
        if self.countable.contains(head) {
            return false;
        }
        if let Some(m) = crate::usage::mass(&self.usage, head, &regular_plural(&self.plural_of, head)) {
            return m;
        }
        let counted = |n: &str| article(&self.articles, n).is_some_and(|a| !a.is_empty());
        if counted(name) || counted(head) {
            return false;
        }
        (!self.nouns.contains(head) && self.adjectives.contains(head)) || MASS_ENDINGS.iter().any(|e| head.ends_with(e))
    }

    /// "a" or "an" by sound.
    pub fn a_or_an(&self, phrase: &str) -> &'static str {
        let w = phrase.to_lowercase();
        let word = w.split(' ').next().unwrap_or("");
        let first = word.chars().next().unwrap_or('x');
        // A short word that is not a dictionary word, or has no vowel, is read letter by
        // letter ("an fbi", "a usb", "an mp3").
        let known = self.nouns.contains(word) || self.adjectives.contains(word);
        if word.len() <= 4 && (!word.contains(['a', 'e', 'i', 'o', 'u', 'y']) || !self.nouns.is_empty() && !known) {
            return if "aefhilmnorsx".contains(first) { "an" } else { "a" };
        }
        if SILENT_H.iter().any(|p| w.starts_with(p)) {
            return "an";
        }
        if YOU_SOUND.iter().any(|p| w.starts_with(p)) {
            return "a";
        }
        if "aeiou".contains(first) { "an" } else { "a" }
    }

    /// The concept with the article it takes ("a firewall", "an apple", "water", "Paris",
    /// "dales").
    pub fn with_article(&self, name: &str) -> String {
        let shown = self.shown(name);
        // A name whose last word writers capitalise ("God", "English", "English Channel")
        // takes no "a"/"an": the same rule as `NameTable::kind`.
        if crate::names::capital_head(&shown) || self.is_proper(name) || self.is_plural(name) || self.is_mass(name) {
            return shown;
        }
        if self.adjectives.contains(name) && !self.nouns.contains(name) {
            return shown;
        }
        format!("{} {shown}", self.a_or_an(&shown))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::surface::ArticleCounts;

    #[test]
    fn articles_plurals_and_names() {
        let mut a = Articles::new();
        a.insert("water".into(), ArticleCounts { a: 0, an: 0, bare: 9, caps: 0, lower: 9 });
        a.insert("cherry".into(), ArticleCounts { a: 4, an: 0, bare: 2, caps: 0, lower: 6 });
        let mut g = Grammar::from_articles(a);
        // Wikipedia usage decides mass nouns; the bare ConceptNet count alone does not.
        g.usage.insert("water".into(), (500, 2));
        g.usage.insert("tumor".into(), (100, 20));
        g.nouns.extend(["dale", "cherry", "mouse", "news", "firewall"].map(String::from));
        g.adjectives.insert("african".into());
        g.singular_of.insert("mice".into(), "mouse".into());
        g.plural_of.insert("mouse".into(), "mice".into());
        g.proper.insert("paris".into());
        g.cased.insert("paris".into(), "Paris".into());
        g.cased.insert("jerusalem cherry".into(), "Jerusalem cherry".into());
        assert_eq!(g.with_article("firewall"), "a firewall");
        assert_eq!(g.with_article("hour"), "an hour");
        assert_eq!(g.with_article("usb"), "a usb");
        assert_eq!(g.with_article("unicorn"), "a unicorn");
        assert_eq!(g.with_article("water"), "water");
        assert_eq!(g.with_article("tumor"), "a tumor");
        assert_eq!(g.with_article("happiness"), "happiness");
        assert_eq!(g.with_article("jerusalem cherry"), "a Jerusalem cherry");
        assert_eq!(g.with_article("paris"), "Paris");
        assert_eq!(g.with_article("african"), "african");
        assert!(g.is_plural("dales") && g.is_plural("mice") && !g.is_plural("news") && !g.is_plural("glass"));
        assert_eq!((g.plural("mouse"), g.plural("cherry"), g.plural("box"), g.plural("day")), ("mice".into(), "cherries".into(), "boxes".into(), "days".into()));
    }
}
