//! "Do you mean Georgia (country) or Georgia (U.S. state)?": which one the next message picks.
//! A slip of the keyboard still picks ("stat"), and a short reply that fits neither is asked
//! about once more, so that the question isn't lost.

use understand::records::Asked;
use understand::talk::yes_no;
use understand::text::words;

use crate::told::is_question;
use crate::turn::Pending;
use crate::{Answerer, Credit, Intent, Reply, Tier, classify};

/// Two items of one name as well known as each other, and the question asked of them.
#[derive(Clone, Debug, PartialEq)]
pub struct Choice {
    pub(crate) asked: Asked,
    pub(crate) question: String,
    pub(crate) items: Vec<almanac::Item>,
    pub(crate) credit: String,
    pub(crate) asked_twice: bool,
}

/// More words than this are more than a pick.
const SHORT: usize = 4;

/// Letters changed, added, left out or swapped with the next one between two words.
fn slips(a: &str, b: &str) -> usize {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let mut d = vec![vec![0usize; b.len() + 1]; a.len() + 1];
    for (i, row) in d.iter_mut().enumerate() {
        row[0] = i;
    }
    for (j, x) in d[0].iter_mut().enumerate() {
        *x = j;
    }
    for i in 1..=a.len() {
        for j in 1..=b.len() {
            let mut least = (d[i - 1][j - 1] + usize::from(a[i - 1] != b[j - 1])).min(d[i - 1][j] + 1).min(d[i][j - 1] + 1);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                least = least.min(d[i - 2][j - 2] + 1);
            }
            d[i][j] = least;
        }
    }
    d[a.len()][b.len()]
}

/// Whether `typed` is `word` with a slip in it, or its start: "stat", "contry", "cuontry".
fn close(typed: &str, word: &str) -> bool {
    let letters = |s: &str| s.chars().all(char::is_alphabetic);
    typed.len() > 2 && word.len() > 3 && letters(typed) && letters(word) && (word.starts_with(typed) || slips(typed, word) <= if word.len() > 6 { 2 } else { 1 })
}

/// Which of two labels a reply picks by a word that only that one has.
fn pick(said: &[String], labels: &[Vec<String>]) -> Option<usize> {
    let only = |same: &dyn Fn(&str, &str) -> bool| {
        let has = |n: usize, x: &str| labels[n].iter().any(|l| same(x, l));
        let fits: Vec<usize> = (0..labels.len()).filter(|&n| said.iter().any(|x| x.len() > 2 && has(n, x) && !has(1 - n, x))).collect();
        (fits.len() == 1).then(|| fits[0])
    };
    only(&|x, l| x == l).or_else(|| only(&close))
}

impl Answerer {
    /// The answer about the one the user picked: "the country", "the one born in 1960", "the
    /// second". The question again, once, when a short reply picks none of them.
    pub(crate) fn chosen(&mut self, c: Choice, line: &str) -> Option<Reply> {
        let w = words(line);
        let labels: Vec<Vec<String>> = c.items.iter().enumerate().map(|(n, i)| words(&self.label(i, c.asked, &c.items[1 - n]))).collect();
        let at = |n: &str, i: usize| w.iter().any(|x| x == n).then_some(i);
        let Some(n) = at("first", 0).or_else(|| at("second", 1)).or_else(|| at("last", 1)).or_else(|| pick(&w, &labels)) else {
            return self.asked_once_more(c, line);
        };
        let item = c.items.into_iter().nth(n)?;
        let name = item.name.clone();
        Some(self.tell_items(vec![item], c.asked, &c.question, &name, &c.credit))
    }

    fn asked_once_more(&mut self, mut c: Choice, line: &str) -> Option<Reply> {
        let says = yes_no(line);
        if says == Some(false) {
            return Some(self.say("declined", Intent::Declined));
        }
        let talk = understand::talk::read(line).is_some() && says.is_none();
        let other = talk || is_question(line) || line.contains('?') || classify(line) != Intent::Unknown(understand::text::normalise(line)) || crate::again::named_again(line);
        if c.asked_twice || other || words(line).len() > SHORT {
            return None;
        }
        c.asked_twice = true;
        let x = format!("{} or {}", self.label(&c.items[0], c.asked, &c.items[1]), self.label(&c.items[1], c.asked, &c.items[0]));
        let text = self.templates.say("which_two", &[("x", &x)]);
        self.pending = Some(Pending::Choose(Box::new(c)));
        (self.last, self.last_facts) = (Credit::NoFacts, Vec::new());
        Some(Reply { text, facts: Vec::new(), intent: Intent::Unclear("which".into()), tier: Tier::Asked })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_slip_still_picks() {
        let labels = [words("Zorbia (country)"), words("Zorbia (U.S. state)")];
        let of = |l: &str| pick(&words(l), &labels);
        for (l, n) in [("state", Some(1)), ("stat", Some(1)), ("the sate", Some(1)), ("contry", Some(0)), ("cuontry", Some(0)), ("the country one", Some(0)), ("zorbia", None), ("blah", None), ("st", None)] {
            assert_eq!(of(l), n, "{l}");
        }
        assert_eq!(pick(&words("1960"), &[words("Ada (born in 1901)"), words("Ada (born in 1960)")]), Some(1));
        assert_eq!(pick(&words("1961"), &[words("Ada (born in 1901)"), words("Ada (born in 1960)")]), None);
    }
}
