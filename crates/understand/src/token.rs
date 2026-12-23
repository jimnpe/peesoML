//! Words, numbers and signs of a line, for the extractors.

#[derive(Clone, Debug, PartialEq)]
pub enum Token {
    /// Lowercase letters and inner apostrophes.
    Word(String),
    /// A number in digits: "512", "1,200", "1.5", ".77", with its text ("07" keeps its zero).
    Digits(f64, String),
    Sign(char),
}

impl Token {
    pub fn word(&self) -> &str {
        match self {
            Token::Word(w) => w,
            _ => "",
        }
    }
}

/// Splits a line; spaces are dropped, "3pm" is a number and a word.
pub fn tokens(line: &str) -> Vec<Token> {
    let c: Vec<char> = line.to_lowercase().replace('’', "'").chars().collect();
    let digit = |i: usize| c.get(i).is_some_and(char::is_ascii_digit);
    let mut out = Vec::new();
    let mut i = 0;
    while i < c.len() {
        let start = i;
        if digit(i) || (c[i] == '.' && digit(i + 1) && !(i > 0 && c[i - 1].is_alphanumeric())) {
            while digit(i) || (c[i..].first() == Some(&',') && (1..4).all(|k| digit(i + k)) && !digit(i + 4)) {
                i += 1;
            }
            if c.get(i) == Some(&'.') && digit(i + 1) {
                i += 1;
                while digit(i) {
                    i += 1;
                }
            }
            let text: String = c[start..i].iter().filter(|x| **x != ',').collect();
            out.push(Token::Digits(text.parse().unwrap_or(0.0), text));
        } else if c[i].is_alphabetic() {
            while i < c.len() && (c[i].is_alphabetic() || (c[i] == '\'' && c.get(i + 1).is_some_and(|n| n.is_alphabetic()))) {
                i += 1;
            }
            out.push(Token::Word(c[start..i].iter().collect()));
        } else {
            if !c[i].is_whitespace() {
                out.push(Token::Sign(c[i]));
            }
            i += 1;
        }
    }
    out
}

/// The words at `i` read one after the other, hyphens between them allowed: the position after
/// them, or `None`. Choices are written "a|b".
pub fn say(t: &[Token], mut i: usize, words: &str) -> Option<usize> {
    for (n, w) in words.split(' ').enumerate() {
        if n > 0 && t.get(i) == Some(&Token::Sign('-')) {
            i += 1;
        }
        let got = t.get(i)?.word();
        if !w.split('|').any(|c| c == got) {
            return None;
        }
        i += 1;
    }
    Some(i)
}
