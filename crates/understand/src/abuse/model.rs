//! The second reader: a linear model over what a line says. Its weights are in
//! `data/crisis/abuse-weights.tsv`, one sign a line, and are learned by
//! `cargo run --release -p understand --example train_abuse` from wordings kept apart from every test.

use std::collections::HashMap;
use std::sync::LazyLock;

const WEIGHTS: &str = include_str!("../../../../data/crisis/abuse-weights.tsv");
/// How sure it has to be. Set on practice messages, never on a test set.
pub const THRESHOLD: f32 = 2.25;

/// Words that stand for the same kind of person: what is learned of a husband holds for a wife.
const PEOPLE: [(&str, &[&str]); 5] = [
    ("<partner>", &["husband", "wife", "boyfriend", "girlfriend", "partner", "ex", "fiance", "hubby", "spouse", "missus"]),
    (
        "<kin>",
        &[
            "dad", "father", "mom", "mother", "stepdad", "stepfather", "stepmom", "stepmum", "stepmother", "uncle", "aunt", "brother", "sister", "cousin", "grandpa", "grandma",
            "grandad", "grandfather", "grandmother", "nan", "granny", "stepbrother", "parents", "son", "daughter", "nephew", "niece",
        ],
    ),
    (
        "<power>",
        &[
            "boss", "manager", "supervisor", "employer", "landlord", "coach", "teacher", "tutor", "professor", "priest", "pastor", "doctor", "nurse", "carer", "caregiver",
            "babysitter", "trainer", "sponsor", "agent", "agency", "recruiter", "owner", "madam",
        ],
    ),
    ("<they>", &["he", "she", "they", "him", "her", "them"]),
    ("<me>", &["i", "me", "my", "mine", "myself", "we", "us", "our"]),
];
/// Parts of words this long count too, so a slip of the keys keeps most of a word.
const PARTS: std::ops::RangeInclusive<usize> = 3..=5;

fn person(w: &str) -> Option<&'static str> {
    PEOPLE.iter().find(|p| p.1.contains(&w)).map(|p| p.0)
}

/// What the model looks at: words; words side by side and one apart; the same with people by
/// their kind; a relative, partner or boss together with any other word; parts of words. A
/// line's start and end count as words.
pub fn features(w: &[String]) -> Vec<String> {
    let padded: Vec<&str> = ["^"].into_iter().chain(w.iter().map(String::as_str)).chain(["$"]).collect();
    let kinds: Vec<&str> = padded.iter().map(|x| person(x).unwrap_or(x)).collect();
    let mut out: Vec<String> = w.to_vec();
    out.extend(padded.windows(2).map(|p| p.join(" ")));
    out.extend(kinds.windows(2).filter(|p| p.iter().any(|x| x.starts_with('<'))).map(|p| p.join(" ")));
    out.extend(w.windows(3).map(|p| format!("{} _ {}", p[0], p[2])));
    for who in kinds.iter().filter(|k| matches!(**k, "<partner>" | "<kin>" | "<power>")) {
        out.extend(w.iter().map(|x| format!("{who} + {x}")));
    }
    for x in w {
        let c: Vec<char> = ['#'].into_iter().chain(x.chars()).chain(['#']).collect();
        out.extend(PARTS.flat_map(|n| c.windows(n).map(|p| format!("~{}", p.iter().collect::<String>()))));
    }
    out.sort();
    out.dedup();
    out
}

/// What one sign counts for in a line with `n` of them: a long message isn't a disclosure for
/// being long.
pub fn share(n: usize) -> f32 {
    1.0 / (n.max(1) as f32).powf(0.25)
}

static TABLE: LazyLock<HashMap<&'static str, f32>> = LazyLock::new(|| {
    WEIGHTS.lines().filter(|l| !l.starts_with("# ")).filter_map(|l| l.split_once('\t')).filter_map(|(f, v)| Some((f, v.parse().ok()?))).collect()
});

/// Above zero leans towards a disclosure.
pub fn score(w: &[String]) -> f32 {
    let bias = TABLE.get("(bias)").copied().unwrap_or(0.0);
    let f = features(w);
    bias + f.iter().filter_map(|f| TABLE.get(f.as_str())).sum::<f32>() * share(f.len())
}
