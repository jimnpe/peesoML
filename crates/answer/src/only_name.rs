//! The name of the thing inside a question, for looking it up: "tate mcrae's age multiplied by
//! 50" is about Tate McRae. A sum, a comparison or what someone has is no part of a name, and
//! what is left is sent only when it can be one.

use understand::text::words;

/// Where a sum starts.
const SUM: [&str; 18] = ["multiplied", "times", "divided", "plus", "minus", "added", "subtracted", "squared", "cubed", "doubled", "halved", "tripled", "percent", "rounded", "converted", "increased", "decreased", "if"];
/// Words that belong to a question, not to a name.
const NO_PART: [&str; 42] = [
    "than", "compared", "versus", "vs", "is", "are", "was", "were", "am", "be", "been", "do", "does", "did", "has", "have", "had", "can", "could", "will", "would", "should", "because", "when", "where", "who", "how", "why", "which", "what", "it", "its", "he", "she", "they", "him", "their", "them", "me", "you", "there", "whose",
];
/// More words than a name typed in small letters has.
const LONGEST: usize = 6;

/// `x` without what isn't the name: from the "'s" of an owner on, and from a sum on. `known`:
/// whether the whole is a name anyway ("schindler's list").
pub(crate) fn bare(x: &str, known: &dyn Fn(&str) -> bool) -> String {
    if known(x) {
        return x.to_string();
    }
    let w = words(x);
    let sum = |i: usize| i > 0 && (SUM.contains(&w[i].as_str()) || ["*", "/", "+", "%"].iter().any(|s| w[i].contains(s)));
    let end = (0..w.len()).find(|&i| sum(i)).unwrap_or(w.len());
    // The longest start that is a name, else the first owner.
    let owners: Vec<usize> = (0..end).filter(|&i| w[i].ends_with("'s") && i + 1 < w.len()).collect();
    if let Some(&first) = owners.first() {
        let start = |n: usize| w[..n].join(" ").trim_end_matches("'s").to_string();
        return (first + 2..=end).rev().map(start).find(|x| known(x)).unwrap_or_else(|| start(first + 1));
    }
    let mut out = w[..end].to_vec();
    // "Half the age of", "the double of": the number words before a name.
    while out.len() > 1 && ["half", "twice", "double", "the"].contains(&out[0].as_str()) && (out[0] != "the" || end < w.len()) {
        out.remove(0);
    }
    out.join(" ")
}

/// Whether what is left can be the name of a thing nobody here knows.
pub(crate) fn nameable(x: &str) -> bool {
    let w = words(x);
    let digits = |s: &String| s.chars().all(|c| c.is_ascii_digit());
    !w.is_empty() && w.len() <= LONGEST && !w.iter().all(digits) && !w.iter().any(|x| SUM.contains(&x.as_str()) || NO_PART.contains(&x.as_str()) || x.ends_with("'s"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_name_is_left() {
        let known = |x: &str| ["dax's list", "wug and dax"].contains(&x);
        for (x, want) in [
            ("ada blick's age multiplied by 50", "ada blick"), ("ada blick's age", "ada blick"), ("ada blick", "ada blick"), ("the mountain goats", "the mountain goats"), ("dax's list", "dax's list"), ("dax's list's length", "dax's list"),
            ("zorbia times 3", "zorbia"), ("wug and dax", "wug and dax"), ("ada blick's mother's age plus 3", "ada blick"),
        ] {
            assert_eq!(bare(x, &known), want, "{x}");
        }
        assert!(["ada blick", "the mountain goats", "area 51"].iter().all(|x| nameable(x)));
        assert!(["older ada or bo than cy", "50", "what they say", "the best way to cook rice if hungry", "one two three four five six seven"].iter().all(|x| !nameable(x)));
    }
}
