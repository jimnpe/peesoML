//! Numbers in digits and words: "512", "1,200", "3/4", "twenty-one", "two and a half", "3k",
//! "a dozen". The rules follow Duckling's English numeral rules (BSD 3-Clause, see
//! THIRD_PARTY_NOTICES.md), rewritten as plain code.

use crate::token::{Token, say};

const ONES: [&str; 20] = [
    "zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven", "twelve", "thirteen", "fourteen", "fifteen", "sixteen", "seventeen", "eighteen", "nineteen",
];
const TENS: [&str; 8] = ["twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety"];
const POWERS: [(&str, f64); 9] = [("hundred", 1e2), ("thousand", 1e3), ("lakh", 1e5), ("crore", 1e7), ("million", 1e6), ("billion", 1e9), ("trillion", 1e12), ("dozen", 12.0), ("score", 20.0)];
const ORDINALS: [&str; 20] = [
    "first", "second", "third", "fourth", "fifth", "sixth", "seventh", "eighth", "ninth", "tenth", "eleventh", "twelfth", "thirteenth", "fourteenth", "fifteenth", "sixteenth", "seventeenth", "eighteenth", "nineteenth", "twentieth",
];

/// A number at `i` and the position after it.
pub type At = Option<(f64, usize)>;

fn small(t: &[Token], i: usize) -> At {
    let w = t.get(i)?.word();
    if let Some(n) = ONES.iter().position(|o| *o == w) {
        return Some((n as f64, i + 1));
    }
    let tens = (TENS.iter().position(|o| *o == w)? as f64 + 2.0) * 10.0;
    let mut j = i + 1;
    if t.get(j) == Some(&Token::Sign('-')) {
        j += 1;
    }
    match t.get(j).and_then(|x| ONES[1..10].iter().position(|o| *o == x.word())) {
        Some(n) => Some((tens + n as f64 + 1.0, j + 1)),
        None => Some((tens, i + 1)),
    }
}

fn power(t: &[Token], i: usize) -> At {
    let w = t.get(i)?.word();
    let w = w.strip_suffix('s').unwrap_or(w);
    POWERS.iter().find(|p| p.0 == w).map(|p| (p.1, i + 1))
}

/// Digits with a fraction or a size letter: "3/4", "100k", "1.2M".
fn digits(t: &[Token], i: usize) -> At {
    let Token::Digits(n, _) = t.get(i)? else { return None };
    if let (Some(Token::Sign('/')), Some(Token::Digits(d, _))) = (t.get(i + 1), t.get(i + 2))
        && *d > 0.0
        && t.get(i + 3) != Some(&Token::Sign('/'))
    {
        return Some((n / d, i + 3));
    }
    Some((*n, i + 1))
}

/// One factor or a sum of falling powers: "two hundred and four", "three million two hundred".
fn whole(t: &[Token], start: usize) -> At {
    let (mut total, mut group, mut i) = (0.0, None::<f64>, start);
    let mut ceiling = f64::INFINITY;
    loop {
        if group.is_none() || group.is_some_and(|g| g >= 100.0 && g % 100.0 == 0.0) {
            // "a hundred and four", "one hundred four"
            let j = if group.is_some() || total > 0.0 { say(t, i, "and").unwrap_or(i) } else { i };
            let next = small(t, j).or_else(|| if total == 0.0 && group.is_none() { digits(t, j) } else { None });
            if let Some((n, k)) = next {
                group = Some(group.unwrap_or(0.0) + n);
                i = k;
            } else if group.is_none() && power(t, i).is_none() {
                break;
            }
        }
        match power(t, i) {
            Some((p, k)) if p == 100.0 && group.is_some_and(|g| g < 100.0) => {
                group = group.map(|g| g * p);
                i = k;
                if small(t, say(t, i, "and").unwrap_or(i)).is_none() && power(t, i).is_none() {
                    break;
                }
            }
            Some((p, k)) if p != 100.0 && p < ceiling => {
                total += group.take().unwrap_or(1.0) * p;
                ceiling = if p >= 1e3 { p } else { 0.0 };
                i = k;
            }
            _ => break,
        }
    }
    (i > start).then_some((total + group.unwrap_or(0.0), i))
}

/// The number that starts at `i`, the longest reading.
pub fn at(t: &[Token], i: usize) -> At {
    if let Some(j) = say(t, i, "minus|negative").or_else(|| (t.get(i) == Some(&Token::Sign('-')) && (i == 0 || matches!(t[i - 1], Token::Sign(_)))).then_some(i + 1)) {
        return at(t, j).filter(|n| n.0 > 0.0).map(|(n, k)| (-n, k));
    }
    if let Some(j) = say(t, i, "a couple of").or_else(|| say(t, i, "a pair of")).or_else(|| say(t, i, "a couple|pair")).or_else(|| say(t, i, "couple of")) {
        return Some((2.0, j));
    }
    if let Some(j) = say(t, i, "a few").or_else(|| say(t, i, "few")) {
        return Some((3.0, j));
    }
    if let Some(j) = say(t, i, "a|an").filter(|j| power(t, *j).is_some()) {
        let (n, k) = whole(t, j)?;
        return Some((n, say(t, k, "of").filter(|_| t[j].word() == "dozen").unwrap_or(k)));
    }
    if say(t, i, "point").is_some() || matches!((t.get(i), t.get(i + 1)), (Some(Token::Digits(..)), Some(Token::Word(w))) if w == "point") {
        return decimal(t, i);
    }
    let (n, j) = whole(t, i)?;
    if let Some(d) = decimal(t, i) {
        return Some(d);
    }
    // Size letters stick to digits.
    if j == i + 1 && matches!(t[i], Token::Digits(..)) {
        let by = match t.get(j).map(Token::word) {
            Some("k") => 1e3,
            Some("m") if n.fract() != 0.0 || n >= 1e3 => 1e6,
            _ => 0.0,
        };
        if by > 0.0 {
            return Some((n * by, j + 1));
        }
    }
    // "two and a half", "5 1/2"
    if let Some(k) = say(t, j, "and a|an half").or_else(|| say(t, j, "and half")) {
        return Some((n + 0.5, k));
    }
    if let Some(k) = say(t, j, "and a|one quarter").or_else(|| say(t, j, "and quarter")) {
        return Some((n + 0.25, k));
    }
    if let Some(k) = say(t, j, "and three quarters|quarter") {
        return Some((n + 0.75, k));
    }
    Some((n, j))
}

/// "two point five", "point 77", with "million" after it.
fn decimal(t: &[Token], i: usize) -> At {
    let (n, j) = if say(t, i, "point").is_some() { (0.0, i) } else { whole(t, i)? };
    let mut k = say(t, j, "point")?;
    let mut text = String::new();
    while let Some(d) = t.get(k).and_then(|x| match x {
        Token::Digits(_, s) => Some(s.clone()),
        x => ONES[..10].iter().position(|o| *o == x.word()).map(|n| n.to_string()),
    }) {
        text += &d;
        k += 1;
    }
    let f: f64 = format!("0.{text}").parse().ok().filter(|_| !text.is_empty() && !text.contains('.'))?;
    Some(match power(t, k) {
        Some((p, e)) => ((n + f) * p, e),
        None => (n + f, k),
    })
}

/// "3rd", "the 15th" (digits), "third", "twenty first".
pub fn ordinal(t: &[Token], i: usize) -> Option<(u32, usize)> {
    match t.get(i)? {
        Token::Digits(n, s) if !s.contains('.') && matches!(t.get(i + 1).map(Token::word), Some("st" | "nd" | "rd" | "th")) => Some((*n as u32, i + 2)),
        Token::Word(w) => {
            if let Some(n) = ORDINALS.iter().position(|o| o == w) {
                return Some((n as u32 + 1, i + 1));
            }
            let tens = match w.as_str() {
                "twenty" => 20,
                "thirty" => 30,
                "thirtieth" => return Some((30, i + 1)),
                _ => return None,
            };
            let j = if t.get(i + 1) == Some(&Token::Sign('-')) { i + 2 } else { i + 1 };
            let n = ORDINALS[..9].iter().position(|o| t.get(j).is_some_and(|x| x.word() == *o))? as u32 + 1;
            Some((tens + n, j + 1))
        }
        _ => None,
    }
}
