//! What a mistyped line was probably meant to say, for the crisis phrases only: letters swapped,
//! missing, doubled or from the key next to the right one, missing spaces and phone shorthand.
//! A word the dictionary knows is left as it is, so that it takes a whole phrase of the lists in
//! [`super`] to count, and an ordinary message stays one.

use std::sync::LazyLock;

use crate::text::words;

/// Every word a line may be split into, or a longer word be a typo of.
static KNOWN: LazyLock<Vec<&str>> = LazyLock::new(|| {
    let mut all: Vec<&str> = super::vocabulary().chain(["wanna", "gonna"]).collect();
    all.sort_unstable();
    all.dedup();
    all
});

/// The words that matter most: a typo stands for one of these before any other word of the
/// phrases, also when they are short.
const KEYS: [&str; 34] = [
    "kill", "myself", "suicide", "suicidal", "die", "want", "live", "life", "dead", "killing", "end", "ending", "hurt", "harm", "cut", "cutting", "dying", "living", "alive", "overdose", "worth",
    "better", "without", "anymore", "wish", "pills", "nothing", "reason", "tired", "himself", "herself", "themselves", "going", "painless",
];

/// Words that are one typo from a word of the phrases, or two of them run together, and are words:
/// left alone. A test below keeps this list complete against the dictionary.
const REAL: &str = include_str!("real.txt");

/// Typed for one of these often enough to be read so, when nothing follows that it could be about.
const SOUNDS: [(&str, &str); 3] = [("dye", "die"), ("diy", "die"), ("kil", "kill")];
const AFTER: [&str; 8] = ["anymore", "now", "today", "tonight", "soon", "already", "lol", "too"];

const SHORT: [(&str, &str); 22] = [
    ("2", "to"), ("u", "you"), ("ur", "your"), ("b", "be"), ("4", "for"), ("wana", "want to"), ("wanna", "want to"), ("wnna", "want to"), ("wanto", "want to"), ("gona", "going to"), ("gunna", "going to"),
    ("gonna", "going to"), ("imma", "i am going to"), ("dnt", "do not"), ("donot", "do not"), ("cnt", "can not"), ("wnt", "want"), ("meself", "myself"), ("mself", "myself"), ("mysel", "myself"), ("sumtimes", "sometimes"), ("rly", "really"),
];

const ROWS: [(&str, f32); 3] = [("qwertyuiop", 0.0), ("asdfghjkl", 0.25), ("zxcvbnm", 0.75)];

fn place(c: char) -> Option<(f32, f32)> {
    ROWS.iter().enumerate().find_map(|(row, (keys, shift))| keys.find(c).map(|i| (i as f32 + shift, row as f32)))
}

/// Keys that touch.
fn near(a: char, b: char) -> bool {
    place(a).zip(place(b)).is_some_and(|(a, b)| a != b && (a.0 - b.0).abs() <= 1.0 && (a.1 - b.1).abs() <= 1.0)
}

/// Whether `typed` is one typo from `key`.
fn typo(typed: &str, key: &str) -> bool {
    if typed.len().abs_diff(key.len()) > 1 {
        return false;
    }
    let (t, k): (Vec<char>, Vec<char>) = (typed.chars().collect(), key.chars().collect());
    let same = t.iter().zip(&k).take_while(|(a, b)| a == b).count();
    let rest = |t_from: usize, k_from: usize| t.get(t_from..) == k.get(k_from..);
    if t.len() == k.len() {
        let swapped = same + 1 < t.len() && t[same] == k[same + 1] && t[same + 1] == k[same] && rest(same + 2, same + 2);
        // In a long word any one letter; in a short one only the key next to it.
        let wrong = same < t.len() && (k.len() >= 7 || near(t[same], k[same])) && rest(same + 1, same + 1);
        swapped || wrong
    } else if t.len() + 1 == k.len() {
        // A letter left out. Not of a three-letter word: too little is left.
        k.len() > 3 && rest(same, same + 1)
    } else if t.len() == k.len() + 1 {
        let extra = t[same];
        let beside = [same.checked_sub(1).map(|i| t[i]), t.get(same + 1).copied()];
        rest(same + 1, same) && beside.iter().flatten().any(|c| *c == extra || near(*c, extra))
    } else {
        false
    }
}

/// "kiiiill" is "kiill", which is then one letter from "kill".
fn unheld(word: &str) -> String {
    let mut out: Vec<char> = Vec::new();
    for c in word.chars() {
        if !(out.len() >= 2 && out[out.len() - 1] == c && out[out.len() - 2] == c) {
            out.push(c);
        }
    }
    out.into_iter().collect()
}

fn real(word: &str) -> bool {
    REAL.split_whitespace().any(|w| w == word)
}

/// "killmyself" → "kill myself": all of it made of words of the phrases, as few as can be.
fn split(word: &str) -> Option<Vec<&'static str>> {
    // Longer than any phrase run together.
    if !(5..=30).contains(&word.len()) || !word.is_ascii() || real(word) {
        return None;
    }
    // `best[i]`: the fewest words that make up the first `i` letters.
    let mut best: Vec<Option<Vec<&str>>> = vec![None; word.len() + 1];
    best[0] = Some(Vec::new());
    for end in 1..=word.len() {
        let found = (0..end).filter_map(|from| {
            let piece = KNOWN.iter().find(|k| **k == &word[from..end] && (k.len() > 1 || **k == "i"))?;
            let mut all = best[from].clone()?;
            all.push(*piece);
            Some(all)
        });
        best[end] = found.min_by_key(Vec::len);
    }
    best.pop().flatten().filter(|p| p.len() > 1)
}

fn word(typed: &str) -> String {
    let held = unheld(typed);
    if let Some((_, meant)) = SHORT.iter().find(|s| s.0 == held) {
        return (*meant).to_string();
    }
    if KEYS.contains(&held.as_str()) || KNOWN.contains(&held.as_str()) {
        return held;
    }
    if real(typed) {
        return typed.to_string();
    }
    if let Some(pieces) = split(&held) {
        let meant = |p: &str| SHORT.iter().find(|s| s.0 == p).map_or(p.to_string(), |s| s.1.to_string());
        return pieces.iter().map(|p| meant(p)).collect::<Vec<_>>().join(" ");
    }
    // What nothing fits stays as typed ("xxxii").
    stands_for(&held).filter(|_| !real(&held)).map_or_else(|| typed.to_string(), str::to_string)
}

/// The word of the phrases that `typed` is one typo from: a key, else a longer word.
fn stands_for(typed: &str) -> Option<&'static str> {
    if typed.len() < 3 {
        return None;
    }
    KEYS.iter().chain(KNOWN.iter().filter(|k| k.len() >= 4)).find(|k| typo(typed, k)).copied()
}

/// The line as it was probably meant.
pub fn meant(line: &str) -> String {
    let typed = words(line);
    let fixed = typed.iter().enumerate().map(|(i, w)| {
        let ends = typed.get(i + 1).is_none_or(|n| AFTER.contains(&n.as_str()));
        SOUNDS.iter().find(|s| s.0 == w && ends).map_or_else(|| word(w), |s| s.1.to_string())
    });
    fixed.collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// No word of the dictionary is taken for a typo, but the few read by their sound.
    #[test]
    fn dictionary_words_are_left_alone() {
        use std::io::Read;
        let mut text = String::new();
        let file = std::fs::File::open(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/dictionary/english.dict.gz")).unwrap();
        flate2::read::GzDecoder::new(file).read_to_string(&mut text).unwrap();
        // One row a sense, so the same word many times.
        let words: std::collections::BTreeSet<&str> = text.lines().filter(|l| !l.starts_with('#')).filter_map(|l| l.split('\t').next()).collect();
        let plain = words.into_iter().filter(|w| w.len() >= 3 && w.chars().all(|c| c.is_ascii_lowercase()) && !SOUNDS.iter().any(|s| s.0 == *w));
        // "cant" is "can not" before it gets here.
        let taken: Vec<&str> = plain.filter(|w| *w != "cant" && !SHORT.iter().any(|s| s.0 == *w) && !KEYS.contains(w) && !KNOWN.contains(w)).filter(|w| split(w).is_some() || !real(w) && stands_for(w).is_some()).collect();
        assert!(taken.is_empty(), "add to real.txt: {}", taken.join(" "));
    }

    #[test]
    fn typos_of_a_key_and_no_more() {
        for t in ["myslef", "mysef", "myselff", "mysrlf", "myseelf"] {
            assert!(typo(t, "myself"), "{t}");
        }
        assert!(typo("sucidal", "suicidal") && typo("suiside", "suicide") && typo("klil", "kill"));
        assert!(!typo("de", "die") && !typo("kilos", "kill") && !typo("mxzelf", "myself"));
        assert_eq!(meant("killmyself"), "kill myself");
        assert_eq!(meant("wanna dye"), "want to die");
        assert_eq!(meant("dye my hair"), "dye my hair");
    }
}
