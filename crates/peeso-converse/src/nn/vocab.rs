//! Words for the network: lower-case tokens (words, punctuation, `{credit1}` markers), a
//! shared vocabulary for frames and sentences, and turning tokens back into a sentence with
//! its capitals (sentence start, "I", and every name as the frame writes it).

use std::collections::HashMap;
use std::io;
use std::path::Path;

use serde::{Deserialize, Serialize};

pub const PAD: u32 = 0;
pub const UNK: u32 = 1;
pub const BOS: u32 = 2;
pub const EOS: u32 = 3;
const SPECIALS: [&str; 4] = ["<pad>", "<unk>", "<s>", "</s>"];

/// Splits a sentence into lower-case tokens: words (with inner `'`, `-`, `.` and `/`),
/// punctuation marks, and `{creditN}` markers.
pub fn tokens(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '{' || c == '<' {
            let close = if c == '{' { '}' } else { '>' };
            if let Some(j) = chars[i..].iter().position(|&x| x == close) {
                out.push(chars[i..=i + j].iter().collect::<String>().to_lowercase());
                i += j + 1;
                continue;
            }
        }
        if c.is_alphanumeric() {
            let mut w = String::new();
            while i < chars.len() {
                let d = chars[i];
                let inner = matches!(d, '\'' | '-' | '.' | '/') && chars.get(i + 1).is_some_and(|n| n.is_alphanumeric()) && !w.is_empty();
                if d.is_alphanumeric() || inner {
                    w.extend(d.to_lowercase());
                    i += 1;
                } else {
                    break;
                }
            }
            out.push(w);
            continue;
        }
        if !c.is_whitespace() {
            out.push(c.to_string());
        }
        i += 1;
    }
    out
}

/// Tokens back to text: no space before punctuation or after an opening bracket, a capital at
/// each sentence start (not after a colon) and on "I", and the written form of any name in `cased` (lower-case
/// phrase → as written), longest first.
pub fn detokenise(toks: &[String], cased: &[(String, String)]) -> String {
    let mut out = String::new();
    for (i, t) in toks.iter().enumerate() {
        let tight = matches!(t.as_str(), "." | "," | "?" | "!" | ":" | ";" | ")") || i > 0 && toks[i - 1] == "(";
        if i > 0 && !tight {
            out.push(' ');
        }
        out.push_str(t);
    }
    let mut words: Vec<String> = out.split(' ').map(str::to_string).collect();
    let mut by_len: Vec<&(String, String)> = cased.iter().collect();
    by_len.sort_by_key(|(l, _)| std::cmp::Reverse(l.split(' ').count()));
    for (low, shown) in by_len {
        let n = low.split(' ').count();
        let low_w: Vec<&str> = low.split(' ').collect();
        let shown_w: Vec<&str> = shown.split(' ').collect();
        if n == 0 || shown_w.len() != n || words.len() < n {
            continue;
        }
        for i in 0..=words.len() - n {
            let bare = |w: &str| w.trim_end_matches(['.', ',', '?', '!', ':', ';']).to_string();
            if (0..n).all(|k| bare(&words[i + k]) == low_w[k]) {
                for k in 0..n {
                    let tail = words[i + k][low_w[k].len()..].to_string();
                    words[i + k] = format!("{}{tail}", shown_w[k]);
                }
            }
        }
    }
    let mut start = true;
    for w in words.iter_mut() {
        if w == "i" || w.starts_with("i'") {
            *w = format!("I{}", &w[1..]);
        }
        if start {
            *w = crate::phrasing::capitalise(w);
        }
        start = w.ends_with(['.', '?', '!']);
    }
    words.join(" ")
}

/// Words that writers capitalise inside a sentence (at least 3 times and in over two thirds of
/// their uses), from the training sentences: lower-case → written form. Used with
/// [`detokenise`] so "upper egypt" comes out "Upper Egypt".
pub fn casing<'a>(sentences: impl Iterator<Item = &'a str>) -> Vec<(String, String)> {
    let mut seen: HashMap<String, (u32, u32, String)> = HashMap::new();
    for s in sentences {
        let mut start = true;
        for w in s.split_whitespace() {
            let bare = w.trim_matches(|c: char| !c.is_alphanumeric());
            if !start && !bare.is_empty() && bare.chars().all(|c| c.is_alphabetic()) {
                let e = seen.entry(bare.to_lowercase()).or_insert((0, 0, String::new()));
                if bare.chars().next().is_some_and(char::is_uppercase) {
                    e.0 += 1;
                    e.2 = bare.to_string();
                } else {
                    e.1 += 1;
                }
            }
            start = w.ends_with(['.', '?', '!']);
        }
    }
    let mut out: Vec<(String, String)> = seen.into_iter().filter(|(_, (up, low, _))| *up >= 3 && *up > 2 * *low).map(|(k, (_, _, w))| (k, w)).collect();
    out.sort();
    out
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Vocab {
    pub words: Vec<String>,
    #[serde(skip)]
    ids: HashMap<String, u32>,
}

impl Vocab {
    /// The `max` most frequent tokens seen at least `min` times, after the special tokens.
    pub fn build<'a>(texts: impl Iterator<Item = &'a [String]>, min: u32, max: usize) -> Self {
        let mut counts: HashMap<&str, u32> = HashMap::new();
        for t in texts {
            for w in t {
                *counts.entry(w.as_str()).or_default() += 1;
            }
        }
        let mut v: Vec<(&str, u32)> = counts.into_iter().filter(|(_, n)| *n >= min).collect();
        v.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
        let words: Vec<String> = SPECIALS.iter().map(|s| s.to_string()).chain(v.into_iter().take(max).map(|(w, _)| w.to_string())).collect();
        Self::from_words(words)
    }

    pub fn from_words(words: Vec<String>) -> Self {
        let ids = words.iter().enumerate().map(|(i, w)| (w.clone(), i as u32)).collect();
        Self { words, ids }
    }

    pub fn len(&self) -> usize {
        self.words.len()
    }

    pub fn is_empty(&self) -> bool {
        self.words.is_empty()
    }

    pub fn id(&self, w: &str) -> u32 {
        self.ids.get(w).copied().unwrap_or(UNK)
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        std::fs::write(path, serde_json::to_string(&self.words)?)
    }

    pub fn load(path: &Path) -> io::Result<Self> {
        let words: Vec<String> = serde_json::from_str(&std::fs::read_to_string(path)?)?;
        Ok(Self::from_words(words))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens_round_trip_with_names() {
        let t = tokens("A firewall's job: block {credit1} Wi-Fi in Paris, e.g. here.");
        assert_eq!(t, ["a", "firewall's", "job", ":", "block", "{credit1}", "wi-fi", "in", "paris", ",", "e.g", ".", "here", "."]);
        let s = detokenise(&tokens("i think paris is in france. yes"), &[("paris".into(), "Paris".into()), ("france".into(), "France".into())]);
        assert_eq!(s, "I think Paris is in France. Yes");
        let v = Vocab::build([t.clone()].iter().map(|x| x.as_slice()), 1, 100);
        assert_eq!((v.id("paris") > EOS, v.id("nothing")), (true, UNK));
    }
}
