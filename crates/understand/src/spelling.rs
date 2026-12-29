//! Casual spelling. Stretched words ("hiii", "whaaat") are put right everywhere, by one rule:
//! no English word has the same letter three times in a row. Other slips are put right only
//! where that is safe: in small talk, and in the words that start a question ("waht is").

use std::collections::HashSet;
use std::sync::LazyLock;

use crate::question::CUES;
use crate::talk;

/// The words of small talk and of questions.
static EVERYDAY: LazyLock<HashSet<&str>> = LazyLock::new(|| talk::everyday().chain(CUES.iter().copied()).collect());
/// Short for something in messages; read so only when the line is small talk then.
const SHORT: [(&str, &str); 12] = [
    ("u", "you"), ("ur", "your"), ("r", "are"), ("pls", "please"), ("plz", "please"), ("thx", "thanks"), ("ty", "thanks"), ("tysm", "thanks"), ("gr8", "great"), ("wat", "what"), ("wut", "what"), ("np", "ok"),
];
/// Words a question starts with; a slip in one of the first three words is taken for these.
const STARTS: [&str; 26] = [
    "what", "where", "when", "which", "why", "who", "how", "does", "are", "is", "the", "can", "could", "would", "tell", "about", "many", "much", "mean", "means", "used", "opposite", "causes", "happens", "capital", "explain",
];
const ROMAN: [char; 7] = ['i', 'v', 'x', 'l', 'c', 'd', 'm'];

/// Whether some letter stands three times in a row.
fn stretched(w: &[char]) -> bool {
    w.windows(3).any(|p| p[0].is_alphabetic() && p[0].eq_ignore_ascii_case(&p[1]) && p[0].eq_ignore_ascii_case(&p[2]))
}

/// Every way to cut each stretch to two letters or one, the longest first.
fn cuts(w: &[char]) -> Vec<String> {
    let mut out = vec![String::new()];
    let mut i = 0;
    while i < w.len() {
        let n = w[i..].iter().take_while(|c| c.eq_ignore_ascii_case(&w[i])).count();
        let keep: &[usize] = if n >= 3 && w[i].is_alphabetic() { &[2, 1] } else { &[n] };
        out = keep.iter().flat_map(|k| out.iter().map(|o| o.clone() + &w[i..i + k].iter().collect::<String>()).collect::<Vec<_>>()).take(16).collect();
        i += n;
    }
    out.sort_by_key(|s| std::cmp::Reverse(s.len()));
    out
}

fn unstretch(word: &str, shouted: bool, known: &dyn Fn(&str) -> bool) -> Option<String> {
    let all: Vec<char> = word.chars().collect();
    let from = all.iter().position(|c| c.is_alphanumeric())?;
    let to = all.iter().rposition(|c| c.is_alphanumeric())? + 1;
    let core = &all[from..to];
    let small: String = core.iter().collect::<String>().to_lowercase();
    // "World War III", "IEEE", "www.": not stretched.
    let name = small.chars().all(|c| ROMAN.contains(&c)) || (!shouted && (core.iter().filter(|c| c.is_uppercase()).count() >= 2 || core.iter().any(|c| c.is_ascii_digit()))) || small.starts_with("www") || small.contains(['.', '/', '@']);
    if !stretched(core) || name || known(&small) {
        return None;
    }
    let cuts = cuts(core);
    let is = |test: &dyn Fn(&str) -> bool| cuts.iter().find(|c| test(&c.to_lowercase()));
    // "Hiii" is "hi" though "hii" may be somewhere in a dictionary.
    let best = is(&|c| EVERYDAY.contains(c)).or_else(|| is(known)).or(cuts.last())?;
    let edge = |c: &[char]| c.iter().collect::<String>();
    Some(edge(&all[..from]) + best + &edge(&all[to..]))
}

/// The line with stretched words cut to size. `known`: whether a dictionary has the word.
pub fn unstretched(line: &str, known: &dyn Fn(&str) -> bool) -> String {
    if !stretched(&line.chars().collect::<Vec<_>>()) {
        return line.to_string();
    }
    let shouted = !line.chars().any(char::is_lowercase);
    line.split(' ').map(|w| unstretch(w, shouted, known).unwrap_or_else(|| w.to_string())).collect::<Vec<_>>().join(" ")
}

/// How likely one slip makes `a` of `b`: 0 is likeliest, `None` is more than one slip.
fn slip(a: &[char], b: &[char]) -> Option<u8> {
    let (short, long) = if a.len() < b.len() { (a, b) } else { (b, a) };
    let same = short.iter().zip(long).take_while(|(x, y)| x == y).count();
    match long.len() - short.len() {
        0 if a[same..].len() >= 2 && a[same] == b[same + 1] && a[same + 1] == b[same] && a[same + 2..] == b[same + 2..] => Some(1),
        0 if same < a.len() && a[same + 1..] == b[same + 1..] => Some(3),
        1 if short[same..] == long[same + 1..] => Some(if same > 0 && long[same - 1] == long[same] { 0 } else { 2 }),
        _ => None,
    }
}

/// The one word of `words` that `word` is a slip of; none when two are as likely.
fn meant<'a>(word: &str, words: impl Iterator<Item = &'a str>) -> Option<&'a str> {
    let w: Vec<char> = word.chars().collect();
    let mut best: Option<(u8, &str)> = None;
    let mut tied = false;
    for c in words {
        let Some(s) = slip(&w, &c.chars().collect::<Vec<_>>()) else { continue };
        // In short words almost anything is one letter away from something.
        if (w.len() < 4 && s > 1) || c.len() < 2 || (w.len() == 4 && s == 3) {
            continue;
        }
        match best {
            Some((b, was)) if s > b || was == c => {}
            Some((b, _)) if s == b => tied = true,
            _ => (best, tied) = (Some((s, c)), false),
        }
    }
    best.filter(|_| !tied).map(|b| b.1)
}

/// `line` with the slips put right that can only be slips, or `None` when there are none.
pub fn corrected(line: &str, known: &dyn Fn(&str) -> bool) -> Option<String> {
    let w = crate::text::words(line);
    let fine = |x: &str| x.len() < 3 || EVERYDAY.contains(x) || known(x) || x.contains(|c: char| c.is_numeric());
    let mark = if line.trim_end().ends_with('?') { "?" } else { "" };
    if w.len() <= 12 && talk::read(line).is_none() {
        let fixed: Vec<&str> = w.iter().map(|x| SHORT.iter().find(|s| s.0 == x).map(|s| s.1).or_else(|| if fine(x) { None } else { meant(x, EVERYDAY.iter().copied()) }).unwrap_or(x)).collect();
        let all = fixed.join(" ") + mark;
        if fixed != w && talk::read(&all).is_some() {
            return Some(all);
        }
    }
    // A word with a capital in the middle of a line is a name.
    let start = |(i, typed): (usize, &str)| {
        let x = typed.trim_matches(|c: char| !c.is_alphanumeric());
        let name = i > 0 && x.starts_with(char::is_uppercase);
        let m = if i > 2 || name || x != typed.trim_end_matches([',', '?']) { None } else { Some(x.to_lowercase()).filter(|x| !fine(x)).and_then(|x| meant(&x, STARTS.into_iter())) };
        m.map_or_else(|| typed.to_string(), |m| typed.replace(x, m))
    };
    let out = line.split(' ').enumerate().map(start).collect::<Vec<_>>().join(" ");
    (out != line).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Act;

    const KNOWN: [&str; 9] = ["bread", "cool", "cat", "teh-tarik", "food", "tank", "world", "war", "hii"];

    fn known(w: &str) -> bool {
        KNOWN.contains(&w)
    }

    #[test]
    fn cuts_stretched_words_and_leaves_the_rest() {
        for (typed, meant) in [
            ("hiii", "hi"), ("Hellooooo!", "Hello!"), ("whaaat is breaaaad??", "what is bread??"), ("that is sooo coool", "that is so cool"), ("YESSSS", "YES"), ("pleeease, tell me", "please, tell me"),
            ("World War III", "World War III"), ("what is IEEE", "what is IEEE"), ("see www.example.com", "see www.example.com"), ("add 1000 to it", "add 1000 to it"), ("wait...", "wait..."), ("goood fooood", "good food"), ("hmmmm", "hmm"), ("noooo", "no"),
        ] {
            assert_eq!(unstretched(typed, &known), meant);
        }
    }

    #[test]
    fn puts_slips_right_in_small_talk_and_question_words() {
        for (typed, act) in [("helo", Act::Greeting), ("thnaks", Act::Thanks), ("thansk a lot", Act::Thanks), ("goodbey", Act::Bye), ("soudns good", Act::Ack), ("not suer", Act::Unsure), ("mabye", Act::Unsure), ("how are u", Act::HowAreYou), ("perfcet", Act::GoodMood)] {
            let fixed = corrected(typed, &known).unwrap_or_else(|| panic!("{typed}"));
            assert_eq!(talk::read(&fixed), Some(act), "{typed} -> {fixed}");
        }
        assert_eq!(corrected("waht is bread", &known).as_deref(), Some("what is bread"));
        assert_eq!(corrected("Waht is teh capital of Zorbia?", &known).as_deref(), Some("what is the capital of Zorbia?"));
        for right in ["what is bread", "hello", "what is a wug", "tank", "who is Thom", "is Hallie a name", "where is Wher", "zorb"] {
            assert_eq!(corrected(right, &known), None, "{right}");
        }
    }
}
