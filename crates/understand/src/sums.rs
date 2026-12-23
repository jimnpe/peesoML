//! Sums: "what is 15% of 80", "add 456 and 781", "7 x 7", "half of 90". A line counts only when
//! all of it is a sum, so "what is 7 up" stays a question. The numbers may be digits or words.

use crate::number;
use crate::token::{Token, say, tokens};

/// Said around a sum.
const ASKING: [&str; 23] = [
    "can you tell me", "could you tell me", "please tell me", "tell me", "can you", "could you", "please", "i need to know", "i want to know", "do you know", "what is", "what's", "whats", "what does",
    "how much is", "how much", "how many is", "calculate", "work out", "compute", "solve", "the answer to", "what",
];
const AFTER: [&str; 7] = ["for me", "please", "equal to", "equal|equals", "make|makes", "come to", "is"];

#[derive(Clone, Copy, Debug, PartialEq)]
struct Value {
    n: f64,
    percent: bool,
}

struct Reader<'a> {
    t: &'a [Token],
    at: usize,
}

impl Reader<'_> {
    fn word(&mut self, w: &str) -> bool {
        say(self.t, self.at, w).map(|j| self.at = j).is_some()
    }

    fn sign(&mut self, any: &[char]) -> Option<char> {
        let Some(Token::Sign(c)) = self.t.get(self.at) else { return None };
        any.contains(c).then(|| {
            self.at += 1;
            *c
        })
    }

    fn atom(&mut self) -> Option<Value> {
        if self.sign(&['(']).is_some() {
            let v = self.sum()?;
            return self.sign(&[')']).map(|_| v);
        }
        if self.sign(&['-', '−']).is_some() || self.word("minus|negative") {
            let v = self.atom()?;
            return Some(Value { n: -v.n, ..v });
        }
        if self.word("the square root of") || self.word("square root of") {
            let v = self.atom()?.n;
            return (v >= 0.0).then(|| Value { n: v.sqrt(), percent: false });
        }
        for (w, k) in [("half", 0.5), ("a half", 0.5), ("a third", 1.0 / 3.0), ("a quarter", 0.25), ("three quarters", 0.75), ("double", 2.0), ("twice", 2.0), ("triple", 3.0)] {
            let start = self.at;
            if self.word(w) {
                let of = self.word("of");
                if of || k > 1.0 {
                    return self.atom().map(|v| Value { n: v.n * k, percent: false });
                }
                self.at = start;
            }
        }
        // "add 2 and 3" must not read "2 and 3" as one number, so "and" ends it here.
        let end = (self.at..self.t.len()).find(|i| self.t[*i].word() == "and" && !hundred_before(self.t, *i)).unwrap_or(self.t.len());
        let (n, j) = number::at(&self.t[..end], self.at)?;
        self.at = j;
        let percent = self.sign(&['%']).is_some() || self.word("percent|percents|percentage|percentages") || self.word("per cent");
        let mut v = Value { n, percent };
        if self.sign(&['^']).is_some() || self.word("to the power of") {
            v.n = v.n.powf(self.atom()?.n);
        } else if self.word("squared") {
            v.n *= v.n;
        } else if self.word("cubed") {
            v.n = v.n.powi(3);
        }
        if v.percent && (self.word("of") || self.word("from")) {
            let whole = self.atom()?;
            return Some(Value { n: v.n / 100.0 * whole.n, percent: false });
        }
        if v.percent && (self.word("off of") || self.word("off")) {
            let whole = self.atom()?;
            return Some(Value { n: whole.n * (1.0 - v.n / 100.0), percent: false });
        }
        Some(v)
    }

    fn product(&mut self) -> Option<Value> {
        let mut v = self.atom()?;
        loop {
            let times = self.sign(&['*', '×']).is_some() || self.word("times by") || self.word("times|x") || self.word("multiplied by");
            if times {
                v = Value { n: v.n * self.atom()?.n, percent: false };
            } else if self.sign(&['/', '÷', ':']).is_some() || self.word("divided by") || self.word("over") {
                let d = self.atom()?.n;
                if d == 0.0 {
                    return None;
                }
                v = Value { n: v.n / d, percent: false };
            } else {
                return Some(v);
            }
        }
    }

    fn sum(&mut self) -> Option<Value> {
        let mut v = self.product()?;
        loop {
            let by = if self.sign(&['+']).is_some() || self.word("plus") || self.word("added to") {
                1.0
            } else if self.sign(&['-', '−']).is_some() || self.word("minus") || self.word("take away") || self.word("less") {
                -1.0
            } else {
                return Some(v);
            };
            let w = self.product()?;
            // "80 plus 10%" is a tenth more.
            v = Value { n: if w.percent && !v.percent { v.n * (1.0 + by * w.n / 100.0) } else { v.n + by * w.n }, percent: v.percent && w.percent };
        }
    }

    /// "the sum of 3, 7, 9 and 24", "add up 8 and 7".
    fn list(&mut self) -> Option<Value> {
        let start = self.at;
        if !["add up", "add together", "add", "the sum of", "sum of", "the total of"].iter().any(|w| self.word(w)) {
            return None;
        }
        let mut n = 0.0;
        for i in 0.. {
            let more = i == 0 || self.sign(&[',']).map(|_| self.word("and")).is_some() || self.word("and|plus|to|with");
            let Some(v) = (if more { self.product() } else { None }) else {
                if i > 1 && !more {
                    return Some(Value { n, percent: false });
                }
                break;
            };
            n += v.n;
        }
        self.at = start;
        None
    }

    /// "subtract 5 from 12", "the difference between 9 and 4".
    fn told(&mut self) -> Option<Value> {
        type Work = fn(f64, f64) -> f64;
        let two: [(&str, &str, Work); 7] = [
            ("subtract", "from", |a, b| b - a), ("take", "from|away from", |a, b| b - a), ("the difference between", "and", |a, b| (a - b).abs()), ("difference between", "and", |a, b| (a - b).abs()),
            ("multiply", "by|and|with|times", |a, b| a * b), ("the product of", "and", |a, b| a * b), ("divide", "by", |a, b| a / b),
        ];
        if let Some(v) = self.list() {
            return Some(v);
        }
        let start = self.at;
        for (w, between, work) in two {
            if self.word(w) {
                if let Some(a) = self.product()
                    && self.word(between)
                    && let Some(b) = self.product()
                {
                    let n = work(a.n, b.n);
                    return n.is_finite().then_some(Value { n, percent: false });
                }
                self.at = start;
            }
        }
        self.sum()
    }
}

/// "a hundred and five".
fn hundred_before(t: &[Token], i: usize) -> bool {
    i > 0 && matches!(t[i - 1].word(), "hundred" | "thousand" | "million")
}

/// At most ten significant digits, without trailing zeros, thousands apart: "1,234.5".
pub fn show(n: f64) -> String {
    if n != 0.0 && (n.abs() >= 1e15 || n.abs() < 1e-6) {
        return format!("{n:.6e}");
    }
    let digits = 10_i32.saturating_sub(n.abs().max(1.0).log10().floor() as i32 + 1).clamp(0, 9) as usize;
    let s = format!("{:.digits$}", n.abs());
    let (whole, part) = s.split_once('.').unwrap_or((&s, ""));
    let mut out = String::new();
    for (i, c) in whole.chars().enumerate() {
        if i > 0 && (whole.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    let part = part.trim_end_matches('0');
    let dot = if part.is_empty() { "" } else { "." };
    let minus = if n < 0.0 && (out != "0" || !part.is_empty()) { "-" } else { "" };
    format!("{minus}{out}{dot}{part}")
}

/// What a sum comes to, or `None` when the line is anything but a sum.
pub fn work_out(line: &str) -> Option<f64> {
    let mut t = tokens(line);
    while matches!(t.last(), Some(Token::Sign('?' | '.' | '!' | '='))) {
        t.pop();
    }
    // "a hundred" is one hundred.
    for i in 1..t.len() {
        if t[i - 1].word() == "a" && matches!(t[i].word(), "hundred" | "thousand" | "million" | "billion") {
            t[i - 1] = Token::Word("one".into());
        }
    }
    let mut start = 0;
    while let Some(j) = ASKING.iter().filter_map(|a| say(&t, start, a)).max() {
        start = j;
    }
    let mut r = Reader { t: &t, at: start };
    let v = r.told()?;
    while let Some(j) = AFTER.iter().filter_map(|a| say(&t, r.at, a)).max() {
        r.at = j;
    }
    // A number alone is no sum.
    let worked = t[start..].iter().filter(|x| !matches!(x, Token::Digits(..))).count() > 0 && number::at(&t, start).is_none_or(|(_, j)| j < r.at);
    (r.at == t.len() && worked && !v.percent && v.n.is_finite()).then_some(v.n)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn works_out_sums() {
        for (line, want) in [
            ("what is 15% of 80?", "12"), ("what's 7 x 7", "49"), ("please add 456 and 781 for me", "1,237"), ("can you tell me what 30% off 279 is", "195.3"),
            ("ten percent of a hundred", "10"), ("seven times seven", "49"), ("2 + 3 * 4", "14"), ("(2+3)*4=", "20"), ("what is half of 90", "45"), ("subtract 5 from 12", "7"),
            ("10 divided by 4", "2.5"), ("square root of 81", "9"), ("9 squared", "81"), ("80 plus 10%", "88"), ("the difference between 4 and 9", "5"),
            ("0.1 + 0.2", "0.3"), ("what is the sum of 3, 7, 9, and 24", "43"), ("add up 8 and 7", "15"), ("3 - 10", "-7"), ("a hundred and five minus five", "100"), ("what does 6 times 7 equal", "42"), ("twice 21", "42"),
        ] {
            assert_eq!(work_out(line).map(show).as_deref(), Some(want), "{line}");
        }
    }

    #[test]
    fn leaves_everything_else_alone() {
        for line in ["what is 7 up", "42", "what is a dozen", "what is 5 divided by 0", "how many days are in a year", "what is love", "5 minus", "15%", "what is", "add salt and pepper", "half of the apples", "what is 911", "take 5"] {
            assert_eq!(work_out(line), None, "{line}");
        }
    }
}
