//! Yes-or-no questions said back as a statement, in the user's own words: "are dolphins fish?"
//! gives "dolphins are fish". Only when the question splits cleanly into a thing and what is
//! asked about it; otherwise there is no sentence, and the reply stays plain.

use understand::text::phrase;

use crate::Answerer;

const VERBS: [&str; 4] = ["is", "are", "was", "were"];
const DETERMINERS: [&str; 3] = ["a", "an", "the"];
const OPENERS: [&str; 14] = ["hey", "hi", "so", "ok", "okay", "well", "and", "but", "oh", "um", "please", "then", "yes", "no"];
/// Never part of a thing or of what is said of it, in a question the rules can turn around.
const LOOSE: [&str; 74] = [
    "there", "it", "this", "that", "these", "those", "they", "he", "she", "we", "you", "i", "me", "us", "them", "him", "her", "my", "your", "our", "their", "his", "its", "any", "some", "other", "another", "else", "all", "both", "one", "in", "on", "at", "to", "for", "of", "from", "with", "by", "about", "and", "or", "but", "if", "than", "as", "like",
    "is", "are", "was", "were", "be", "do", "does", "did", "can", "could", "will", "would", "have", "has", "had", "not", "so", "too", "very", "what", "who", "how", "when", "where", "why", "also",
];

/// The parts of a question: verb, thing, what is asked about it, as typed.
fn split(line: &str) -> Option<(String, Vec<String>, Vec<String>)> {
    let mut w: Vec<String> = line.split_whitespace().map(|x| x.trim_matches(|c: char| !c.is_alphanumeric()).to_string()).filter(|x| !x.is_empty()).collect();
    // A mark inside the line means more than one sentence.
    let inner = line.trim().trim_end_matches(['?', '.', '!', ' ']);
    if inner.contains(['?', '!', ';', ':']) || inner.contains(". ") {
        return None;
    }
    while w.len() > 1 && OPENERS.contains(&w[0].to_lowercase().as_str()) {
        w.remove(0);
    }
    let verb = w.first()?.to_lowercase();
    if !VERBS.contains(&verb.as_str()) || w.len() < 3 {
        return None;
    }
    let rest = w.split_off(1);
    let at = (1..rest.len() - 1).find(|&i| i > 1 - usize::from(!article(&rest[0])) && ["a", "an"].contains(&rest[i].to_lowercase().as_str())).unwrap_or(rest.len() - 1);
    let (x, y) = rest.split_at(at);
    Some((verb, x.to_vec(), y.to_vec()))
}

fn article(w: &str) -> bool {
    DETERMINERS.contains(&w.to_lowercase().as_str())
}

impl Answerer {
    /// The statement a yes-or-no question asks about.
    pub(crate) fn whether(&self, line: &str) -> Option<(String, String, String)> {
        let (verb, x, y) = split(line)?;
        let bare = |v: &[String]| v.iter().skip(usize::from(article(&v[0]))).cloned().collect::<Vec<_>>();
        let whole = |v: &[String]| {
            let b = bare(v);
            let name = b.join(" ");
            let named = || self.knowledge.names(&phrase(&name.to_lowercase()), true) || self.knowledge.dictionaries.iter().any(|d| !d.senses(&name).is_empty());
            let proper = || b.iter().all(|w| w.starts_with(char::is_uppercase));
            !b.is_empty() && b.len() <= 4 && !b.iter().any(|w| LOOSE.contains(&w.to_lowercase().as_str())) && (b.len() == 1 || proper() || named())
        };
        (whole(&x) && whole(&y)).then(|| (x.join(" "), verb, y.join(" ")))
    }

    /// Yes, no and "not that I know of" said with the user's own words, or plainly.
    pub(crate) fn said_whether(&self, line: &str, x: &str, y: &str, text: String) -> String {
        let said = self.whether(line);
        if text == self.templates.say("none_known", &[("fact", &format!("{x} is {y}"))]) {
            return match said {
                Some((x, verb, y)) => self.templates.say("none_known", &[("fact", &format!("{x} {verb} {y}"))]),
                None => self.templates.say("unknown", &[]),
            };
        }
        let Some((x, verb, y)) = said else { return text };
        let Some(first) = text.split_inclusive('.').next().filter(|f| f.starts_with("Yes, ") || f.starts_with("No, ")).map(str::to_string) else { return text };
        let new = if first.contains(" can be ") {
            format!("Yes, {x} can be {y}.")
        } else if first.starts_with("No, ") {
            format!("No, {x} {verb} not {y}.")
        } else {
            format!("Yes, {x} {verb} {y}.")
        };
        text.replacen(&first, &new, 1)
    }
}

#[cfg(test)]
mod tests {
    use super::split;

    #[test]
    fn splits_what_is_asked() {
        let s = |l: &str| split(l).map(|(v, x, y)| format!("{} {v} {}", x.join(" "), y.join(" ")));
        assert_eq!(s("Are dolphins fish?").unwrap(), "dolphins are fish");
        assert_eq!(s("so is the sky blue").unwrap(), "the sky is blue");
        assert_eq!(s("is a tomato a fruit?").unwrap(), "a tomato is a fruit");
        assert_eq!(s("Is a cat an animal?").unwrap(), "a cat is an animal");
        assert!(s("Is he rated? I'd like his number.").is_none());
        assert!(s("does it rain").is_none());
    }
}
