//! Takes out what looks like a secret: known shapes of keys, long random-looking strings, card
//! numbers, and what stands after "my password is". Rules like these can miss things.

/// What someone calls a secret, longest first.
const CALLED: &[(&str, &str)] = &[
    ("recovery phrase", "password"), ("recovery code", "password"), ("seed phrase", "password"), ("security code", "password"), ("access code", "password"), ("door code", "password"), ("alarm code", "password"), ("private key", "key"), ("secret key", "key"), ("access key", "key"), ("api key", "key"), ("apikey", "key"), ("api_key", "key"), ("wifi key", "password"), ("licence key", "key"), ("license key", "key"),
    ("pin code", "password"), ("pin number", "password"), ("passphrase", "password"), ("passwords", "password"), ("password", "password"), ("passwort", "password"), ("passcode", "password"), ("passwd", "password"), ("password's", "password"), ("credentials", "password"), ("credential", "password"), ("token", "key"), ("secret", "password"), ("cvv", "password"), ("pwd", "password"), ("pin", "password"), ("login", "password"),
];
/// How the shared part of common keys begins.
const PREFIXES: &[&str] = &["peeso-", "sk-", "sk_", "pk_", "rk_", "ghp_", "gho_", "ghs_", "ghu_", "github_pat_", "glpat-", "xoxb-", "xoxp-", "xoxa-", "xapp-", "akia", "asia", "aiza", "ya29.", "eyj", "hf_", "npm_", "pypi-", "sg.", "whsec_", "shpat_", "dop_v1_", "bearer_", "tskey-"];
/// Between a secret's name and the secret: "password for the wifi is now …".
const IS: &[&str] = &["is", "are", "was", "=", ":", "to", "be", "becomes", "equals", "it's", "its"];
/// "It opens with 4471 as the code": a number is one when a line has a word of both.
const LOCKS: &[&str] = &["safe", "lock", "locks", "locker", "alarm", "gate", "door", "garage", "vault", "unlock", "unlocks", "open", "opens"];
const CODES: &[&str] = &["code", "codes", "combination", "digits"];
const PLAIN: &[&str] = &["yes", "no", "ok", "okay", "thanks", "thank", "you", "hi", "hello", "bye", "what", "why", "who", "when", "where", "how", "sure", "please", "stop", "nothing", "never", "good", "great"];

/// The secrets of one report, and what each looks like.
pub struct Secrets(Vec<(String, &'static str)>);

fn bare(w: &str) -> &str {
    w.trim_matches(|c: char| matches!(c, '"' | '\'' | '`' | ',' | ';' | '(' | ')' | '<' | '>' | '“' | '”' | '‘' | '’' | '[' | ']' | '{' | '}')).trim_end_matches(['.', '!', '?', ':'])
}

fn card(digits: &str) -> bool {
    let sum: u32 = digits.bytes().rev().enumerate().map(|(i, b)| { let d = u32::from(b - b'0') * if i % 2 == 1 { 2 } else { 1 }; if d > 9 { d - 9 } else { d } }).sum();
    (13..=19).contains(&digits.len()) && sum.is_multiple_of(10) && digits.bytes().any(|b| b != b'0')
}

/// Letters and digits mixed as nobody writes them: "a8Kd03…".
fn random(w: &str) -> bool {
    let count = |f: fn(&char) -> bool| w.chars().filter(f).count();
    let (digits, upper, lower) = (count(char::is_ascii_digit), count(char::is_ascii_uppercase), count(char::is_ascii_lowercase));
    let key = w.chars().all(|c| c.is_ascii_alphanumeric() || "-_+/=.~".contains(c)) && !w.contains("://") && !w.starts_with("www.");
    key && w.len() >= 20 && (digits >= 3 && upper + lower >= 3 || upper >= 4 && lower >= 4 && digits >= 1) && w.split(['-', '_', '/', '.']).any(|p| p.len() >= 12 || p.len() >= 8 && p.chars().any(|c| c.is_ascii_digit()))
}

/// "Tr0ub4dor", "x9!kk": not a word of any language.
fn odd(w: &str) -> bool {
    let has = |f: fn(char) -> bool| w.chars().any(f);
    w.chars().count() >= 4 && has(|c| c.is_ascii_digit()) || w.chars().count() >= 6 && w.chars().any(|c| "!@#$%^&*_+=~|\\".contains(c))
}

/// Where the sentence that starts at `from` ends.
fn sentence_end(text: &str, from: usize) -> usize {
    let b = text.as_bytes();
    (from..b.len()).find(|&i| b[i] == b'\n' || matches!(b[i], b'.' | b'!' | b'?') && b.get(i + 1).is_some_and(u8::is_ascii_whitespace)).unwrap_or(b.len())
}

/// Every place where a secret's name stands as a word, and where it ends.
fn named(text: &str) -> Vec<(usize, usize, &'static str)> {
    let low = text.to_ascii_lowercase();
    let word = |c: Option<char>| c.is_some_and(char::is_alphanumeric);
    let mut out: Vec<(usize, usize, &'static str)> = Vec::new();
    for (name, kind) in CALLED {
        for (i, _) in low.match_indices(name) {
            let end = i + name.len();
            if !word(low[..i].chars().next_back()) && !word(low[end..].chars().next()) && !out.iter().any(|o| i < o.1 && o.0 < end) {
                out.push((i, end, kind));
            }
        }
    }
    out.sort_unstable();
    out
}

impl Secrets {
    /// Reads the messages in order: a bare word after "what's your password?" is one too.
    pub fn find(texts: &[&str]) -> Self {
        let mut found: Vec<(String, &'static str)> = Vec::new();
        let mut asked: Option<(&'static str, u8)> = None;
        for text in texts {
            for w in text.split_whitespace() {
                // "key=abc" and "https://name:word@host" hold it after a sign.
                if let Some((login, _)) = w.split_once("://").and_then(|(_, r)| r.split_once('@'))
                    && let Some((_, p)) = login.split_once(':')
                {
                    found.push((p.to_string(), "password"));
                }
                for part in [w, w.rsplit(['=', ':']).next().unwrap_or(w)].map(bare) {
                    let low = part.to_ascii_lowercase();
                    let known = PREFIXES.iter().any(|p| low.starts_with(p)) && part.len() >= 12 && part.chars().any(|c| c.is_ascii_digit());
                    if known || random(part) {
                        found.push((part.to_string(), "key"));
                    }
                }
            }
            numbers(text, &mut found);
            let mut from = 0;
            while let Some(i) = text[from..].find("-----BEGIN ").map(|i| i + from) {
                let end = text[i..].find("-----END ").map_or(text.len(), |e| (i + e + 9..=text.len()).find(|&n| text[..n].ends_with("-----")).unwrap_or(text.len()));
                found.push((text[i..end].to_string(), "private key"));
                from = end;
            }
            let low: Vec<String> = text.split_whitespace().map(|w| bare(w).to_lowercase()).collect();
            if [LOCKS, CODES].iter().all(|list| low.iter().any(|w| list.contains(&w.as_str()))) {
                found.extend(low.iter().filter(|w| w.len() >= 3 && w.bytes().all(|b| b.is_ascii_digit())).map(|w| (w.clone(), "password")));
            }
            // "User kim, pass t7mango".
            found.extend(low.windows(2).filter(|w| ["pass", "pw", "psw"].contains(&w[0].as_str()) && odd(&w[1])).map(|w| (w[1].clone(), "password")));
            let names = named(text);
            for &(start, end, kind) in &names {
                // "A password is a secret word" tells nobody's.
                let before = text[..start].split_whitespace().next_back().unwrap_or("").to_lowercase();
                let verb = before == "to" && ["pin", "login", "token"].contains(&text[start..end].to_lowercase().as_str());
                if !verb && !["a", "an", "any", "every", "strong", "good", "called", "word"].contains(&before.as_str()) && let Some(s) = said_after(text, end) {
                    found.push((s, kind));
                }
            }
            let mut w = text.split_whitespace();
            if let (Some((kind, 2)), Some(one), None) = (asked, w.next(), w.next())
                && names.is_empty()
                && !PLAIN.contains(&bare(one).to_lowercase().as_str())
            {
                found.push((bare(one).to_string(), kind));
            } else if let Some(kind) = asked.map(|a| a.0).or(names.first().map(|n| n.2)) {
                found.extend(text.split_whitespace().map(bare).filter(|w| odd(w)).map(|w| (w.to_string(), kind)));
            }
            // It counts for the next two messages: the reply, and what is said to that.
            asked = names.first().map(|n| (n.2, 2)).or(asked.filter(|a| a.1 > 1).map(|a| (a.0, a.1 - 1)));
        }
        found.retain(|f| f.0.trim().chars().count() >= 3);
        found.sort_by_key(|f| std::cmp::Reverse(f.0.len()));
        found.dedup();
        Self(found)
    }

    /// `text` with a placeholder for each of them.
    pub fn clean(&self, text: &str) -> String {
        let mut out = text.to_string();
        for (s, kind) in &self.0 {
            let mark = format!("[removed: looks like a {kind}]");
            // Whole words only, and in any case: "Falcon" isn't in "falconry".
            let mut from = 0;
            while let Some(i) = out[from..].to_ascii_lowercase().find(&s.to_ascii_lowercase()).map(|i| i + from) {
                let end = i + s.len();
                let word = |c: Option<char>| c.is_some_and(char::is_alphanumeric);
                if word(out[..i].chars().next_back()) && word(s.chars().next()) || word(out[end..].chars().next()) && word(s.chars().next_back()) {
                    from = i + s.chars().next().map_or(1, char::len_utf8);
                    continue;
                }
                out.replace_range(i..end, &mark);
                from = i + mark.len();
            }
        }
        out
    }
}

/// What is said to be the secret named before `end`: the rest of the sentence after "is", ":" …
fn said_after(text: &str, end: usize) -> Option<String> {
    let stop = sentence_end(text, end);
    let rest = &text[end..stop];
    if text[stop..].starts_with('?') || text.trim_end().ends_with('?') && stop == text.len() {
        return None;
    }
    let mut at = 0;
    let mut value = None;
    for (n, w) in rest.split_whitespace().enumerate() {
        let i = rest[at..].find(w)? + at;
        at = i + w.len();
        let low = w.to_lowercase();
        if n == 0 && i == 0 && w.starts_with([':', '=']) && w.len() > 1 {
            value = Some(&rest[1..]);
        } else if IS.contains(&low.as_str()) || low.ends_with([':', '=']) {
            value = Some(&rest[at..]);
        } else {
            // "Password hunter2".
            if n == 0 && odd(bare(w)) {
                value = Some(&rest[i..]);
            }
            if n < 7 && value.is_none() {
                continue;
            }
        }
        break;
    }
    let v = value?.trim();
    let v = ["now ", "currently ", "still ", "set to "].iter().find_map(|p| v.strip_prefix(p)).unwrap_or(v);
    let v = v.trim_matches(|c: char| c.is_whitespace() || matches!(c, '"' | '\'' | '`' | '“' | '”' | ':' | '=')).trim_end_matches(['.', '!', ',']);
    (!v.is_empty()).then(|| v.to_string())
}

/// Card numbers, also written in groups.
fn numbers(text: &str, found: &mut Vec<(String, &'static str)>) {
    let mut start = None;
    for (i, c) in text.char_indices().chain([(text.len(), 'x')]) {
        if c.is_ascii_digit() || start.is_some() && (c == ' ' || c == '-') {
            start.get_or_insert(i);
        } else if let Some(s) = start.take() {
            let run = text[s..i].trim_end_matches([' ', '-']);
            if card(&run.chars().filter(char::is_ascii_digit).collect::<String>()) {
                found.push((run.to_string(), "card number"));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clean(texts: &[&str]) -> Vec<String> {
        let s = Secrets::find(texts);
        texts.iter().map(|t| s.clean(t)).collect()
    }

    #[test]
    fn takes_out_what_is_said_to_be_a_secret() {
        for (line, secret) in [
            ("my wifi password is blue horse battery", "blue horse"), ("Password: hunter2", "hunter2"), ("the pin for the safe is 4471.", "4471"), ("password=qwerty", "qwerty"), ("api key: abc", "abc"),
            ("remember that my door code is 9921", "9921"), ("I changed my password to Mango! It works.", "Mango"), ("log in at https://ann:tulip@example.org/x", "tulip"), ("my password hunter2 fails", "hunter2"), ("the vault opens with 5512 as its code", "5512"), ("user kim, pass t7mango", "t7mango"),
        ] {
            let got = &clean(&[line])[0];
            assert!(!got.contains(secret) && got.contains("[removed: looks like a"), "{line}: {got}");
        }
    }

    #[test]
    fn takes_out_what_looks_like_a_key() {
        // Made up here, so that no scanner takes this file for a leak.
        let long = format!("{}{}", "aB3dE5fG7h", "J9kL1mN3pQ5rS7tU");
        for key in [format!("peeso-{long}"), format!("sk-{long}"), format!("ghp_{long}"), long.clone(), "4111 1111 1111 1111".to_string(), format!("-----BEGIN {} KEY----- {long} -----END {} KEY-----", "PRIVATE", "PRIVATE")] {
            let got = &clean(&[&format!("why does {key} fail?")])[0];
            assert!(!got.contains(&key[6..12]) && got.ends_with("fail?"), "{got}");
        }
    }

    #[test]
    fn a_secret_goes_everywhere_once_it_is_known() {
        let got = clean(&["what is my wifi password?", "You told me that your wifi password is Falcon.", "falcon doesn't work", "I don't know."]);
        assert!(got.iter().all(|t| !t.to_lowercase().contains("falcon")) && got[0] == "what is my wifi password?", "{got:?}");
        assert_eq!(clean(&["what's your password?", "sesame"])[1], "[removed: looks like a password]");
    }

    #[test]
    fn ordinary_talk_stays_as_it_is() {
        for line in ["what is a password?", "A password is a secret word that lets someone in.", "how do I make a strong password?", "when was the Eiffel Tower built in 1889?", "the population is 12,345,678 (2021)", "https://en.wikipedia.org/wiki/Internationalization_and_localization", "it's Thursday 24 December 2026", "I need to pin this to the wall", "how do I pass my driving test in 2027?", "what is the number of the door in 1984?"] {
            assert_eq!(clean(&[line])[0], line);
        }
    }
}
