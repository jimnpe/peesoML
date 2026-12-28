//! A small reader for the WordNet 3.0 database files (`data.*`, `index.*`, `noun.exc`), enough
//! for usage domains, hypernyms, glosses and sense order. Read once at build time; nothing of
//! it is kept at answer time except what the builders write out.

use std::collections::HashMap;
use fs_err as fs;
use std::io;
use std::path::Path;

pub const POS: [(char, &str); 4] = [('n', "noun"), ('v', "verb"), ('a', "adj"), ('r', "adv")];

#[derive(Clone, Debug)]
pub struct Pointer {
    pub symbol: String,
    pub target: (char, u32),
    /// Source word number (1-based) for a lexical pointer, 0 when it is about the whole synset.
    pub source_word: u16,
}

#[derive(Clone, Debug)]
pub struct Synset {
    pub pos: char,
    pub offset: u32,
    /// Lemmas, lowercased, underscores as spaces.
    pub lemmas: Vec<String>,
    /// The same lemmas with their capitals ("PIN").
    pub written: Vec<String>,
    pub pointers: Vec<Pointer>,
    pub gloss: String,
}

pub struct WordNet {
    pub synsets: HashMap<(char, u32), Synset>,
    /// word → its senses in WordNet's order, per part of speech.
    pub index: HashMap<(String, char), Vec<u32>>,
    /// base noun → irregular plural forms (`noun.exc`).
    pub plurals: HashMap<String, Vec<String>>,
}

fn written(lemma: &str) -> String {
    lemma.split('(').next().unwrap_or(lemma).replace('_', " ")
}

pub fn clean(lemma: &str) -> String {
    written(lemma).to_lowercase()
}

fn parse_data_line(pos: char, line: &str) -> Option<Synset> {
    let (head, gloss) = line.split_once(" | ").unwrap_or((line, ""));
    let mut t = head.split_whitespace();
    let offset: u32 = t.next()?.parse().ok()?;
    let _lex_file = t.next()?;
    let ss_type = t.next()?;
    let pos = if ss_type == "s" { 'a' } else { pos };
    let w_cnt = usize::from_str_radix(t.next()?, 16).ok()?;
    let (mut lemmas, mut as_written) = (Vec::with_capacity(w_cnt), Vec::with_capacity(w_cnt));
    for _ in 0..w_cnt {
        let lemma = t.next()?;
        lemmas.push(clean(lemma));
        as_written.push(written(lemma));
        t.next()?;
    }
    let p_cnt: usize = t.next()?.parse().ok()?;
    let mut pointers = Vec::with_capacity(p_cnt);
    for _ in 0..p_cnt {
        let symbol = t.next()?.to_string();
        let off: u32 = t.next()?.parse().ok()?;
        let tpos = match t.next()? {
            "s" => 'a',
            p => p.chars().next()?,
        };
        let st = t.next()?;
        let source_word = u16::from_str_radix(st.get(0..2)?, 16).ok()?;
        pointers.push(Pointer { symbol, target: (tpos, off), source_word });
    }
    Some(Synset { pos, offset, lemmas, written: as_written, pointers, gloss: gloss.trim().to_string() })
}

impl WordNet {
    pub fn open(dict: &Path) -> io::Result<Self> {
        let mut synsets = HashMap::new();
        let mut index = HashMap::new();
        for (pos, name) in POS {
            let data = fs::read_to_string(dict.join(format!("data.{name}")))?;
            for line in data.lines().filter(|l| !l.starts_with("  ")) {
                if let Some(s) = parse_data_line(pos, line) {
                    synsets.insert((s.pos, s.offset), s);
                }
            }
            let idx = fs::read_to_string(dict.join(format!("index.{name}")))?;
            for line in idx.lines().filter(|l| !l.starts_with("  ")) {
                let t: Vec<&str> = line.split_whitespace().collect();
                let (Some(lemma), Some(cnt)) = (t.first(), t.get(2).and_then(|c| c.parse::<usize>().ok())) else { continue };
                let offs: Vec<u32> = t[t.len().saturating_sub(cnt)..].iter().filter_map(|o| o.parse().ok()).collect();
                index.insert((clean(lemma), pos), offs);
            }
        }
        let mut plurals: HashMap<String, Vec<String>> = HashMap::new();
        for line in fs::read_to_string(dict.join("noun.exc")).unwrap_or_default().lines() {
            let mut t = line.split_whitespace();
            if let (Some(form), Some(base)) = (t.next(), t.next()) {
                plurals.entry(clean(base)).or_default().push(clean(form));
            }
        }
        Ok(Self { synsets, index, plurals })
    }

    pub fn get(&self, key: (char, u32)) -> Option<&Synset> {
        self.synsets.get(&key)
    }

    /// "man.n.01" → the synset (the word's first noun sense).
    pub fn by_name(&self, name: &str) -> Option<&Synset> {
        let mut parts = name.rsplitn(3, '.');
        let (num, pos, word) = (parts.next()?, parts.next()?.chars().next()?, parts.next()?);
        let n: usize = num.parse().ok()?;
        let off = *self.index.get(&(clean(word), pos))?.get(n.checked_sub(1)?)?;
        self.get((if pos == 's' { 'a' } else { pos }, off))
    }

    /// The synset's name, as `by_name` reads it ("man.n.01"), from its first lemma.
    pub fn name_of(&self, s: &Synset) -> String {
        let lemma = &s.lemmas[0];
        let n = self.index.get(&(lemma.clone(), s.pos)).and_then(|v| v.iter().position(|&o| o == s.offset)).map_or(0, |i| i + 1);
        format!("{}.{}.{n:02}", lemma.replace(' ', "_"), s.pos)
    }

    /// Targets of pointers with this symbol.
    pub fn linked<'a>(&'a self, s: &'a Synset, symbols: &'a [&str]) -> impl Iterator<Item = &'a Synset> + 'a {
        s.pointers.iter().filter(|p| symbols.contains(&p.symbol.as_str())).filter_map(|p| self.get(p.target))
    }

    /// Every hypernym (and instance hypernym) above `s`.
    pub fn ancestors<'a>(&'a self, s: &'a Synset) -> Vec<&'a Synset> {
        let mut out: Vec<&Synset> = Vec::new();
        let mut todo = vec![s];
        while let Some(x) = todo.pop() {
            for h in self.linked(x, &["@", "@i"]) {
                if !out.iter().any(|o| o.offset == h.offset && o.pos == h.pos) {
                    out.push(h);
                    todo.push(h);
                }
            }
        }
        out
    }

    /// Hyponyms of `s` down to `depth` levels (0 = only `s`), with their depth and the branch
    /// they are under (the hyponym of `s` they descend from; `s` itself for `s`). Instances
    /// (named individuals) are not followed.
    pub fn below<'a>(&'a self, s: &'a Synset, depth: usize) -> Vec<(&'a Synset, usize, &'a Synset)> {
        let mut out = vec![(s, 0, s)];
        let mut i = 0;
        while i < out.len() {
            let (x, d, branch) = out[i];
            if d < depth {
                for h in self.linked(x, &["~"]) {
                    if !out.iter().any(|(o, _, _)| o.offset == h.offset && o.pos == h.pos) {
                        out.push((h, d + 1, if d == 0 { h } else { branch }));
                    }
                }
            }
            i += 1;
        }
        out
    }

    /// Number of senses of `word` over every part of speech.
    pub fn sense_count(&self, word: &str) -> usize {
        POS.iter().map(|(p, _)| self.index.get(&(word.to_string(), *p)).map_or(0, Vec::len)).sum()
    }

    /// Regular and irregular plural forms of a noun (irregular ones of its last word too:
    /// "female child" → "female children").
    pub fn plural_forms(&self, noun: &str) -> Vec<String> {
        let mut v = self.plurals.get(noun).cloned().unwrap_or_default();
        if v.is_empty()
            && let Some((head, last)) = noun.rsplit_once(' ')
        {
            v.extend(self.plurals.get(last).into_iter().flatten().map(|p| format!("{head} {p}")));
        }
        if v.is_empty() {
            v.push(self.man_plural(noun).unwrap_or_else(|| regular_plural(noun)));
        }
        v
    }

    /// "irishwoman" → "irishwomen", "frenchman" → "frenchmen" when what comes before "man" is
    /// itself a word ("german" and "roman" are not compounds).
    fn man_plural(&self, noun: &str) -> Option<String> {
        let stem = noun.strip_suffix("woman").or_else(|| noun.strip_suffix("man"))?;
        let word = stem.rsplit(' ').next().unwrap_or(stem);
        let known = word.len() >= 3 && POS.iter().any(|(p, _)| self.index.contains_key(&(word.to_string(), *p)));
        (known || stem.is_empty() || stem.ends_with(' ')).then(|| format!("{}{}", stem, if noun.ends_with("woman") { "women" } else { "men" }))
    }
}

/// English regular plural of the last word (irregular ones such as "-man" come from `noun.exc`).
pub fn regular_plural(noun: &str) -> String {
    let (head, last) = noun.rsplit_once(' ').map_or(("", noun), |(h, l)| (h, l));
    let p = if last == "person" {
        "people".to_string()
    } else if last.ends_with("ese") {
        last.to_string()
    } else if ["s", "x", "z", "ch", "sh"].iter().any(|e| last.ends_with(e)) {
        format!("{last}es")
    } else if last.ends_with('y') && !last.ends_with("ay") && !last.ends_with("ey") && !last.ends_with("oy") {
        format!("{}ies", &last[..last.len() - 1])
    } else {
        format!("{last}s")
    };
    if head.is_empty() { p } else { format!("{head} {p}") }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_a_data_line_and_plurals() {
        let line = "10287213 18 n 02 man 0 adult_male 0 002 @ 09605289 n 0000 ;u 06228549 n 0102 | an adult person who is male";
        let s = parse_data_line('n', line).unwrap();
        assert_eq!(s.lemmas, ["man", "adult male"]);
        assert_eq!(s.pointers[1].symbol, ";u");
        assert_eq!(s.pointers[1].source_word, 1);
        assert_eq!(s.gloss, "an adult person who is male");
        assert_eq!(regular_plural("baby"), "babies");
        assert_eq!(regular_plural("old person"), "old people");
        assert_eq!(regular_plural("boy"), "boys");
        assert_eq!(regular_plural("japanese"), "japanese");
    }
}
