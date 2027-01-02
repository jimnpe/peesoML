//! Reading what was typed and what a dictionary wrote, for abbreviations.

use super::as_typed;

/// Written with capitals or digits past its first letter ("DHCP", "IPv6").
pub(super) fn written(word: &str) -> bool {
    word.chars().skip(1).any(|c| c.is_uppercase() || c.is_ascii_digit())
}

/// `x` was typed as an abbreviation is, in a line that isn't all capitals. Then the word it was
/// typed as is meant: "CPUs" is the plural of "CPU", and nothing else is cut off.
pub(super) fn capitals(line: &str, x: &str) -> Option<String> {
    let typed = as_typed(line, x);
    let digit = typed.chars().any(|c| c.is_ascii_digit()) && typed.chars().any(char::is_alphabetic);
    let big = typed.chars().filter(|c| c.is_uppercase()).count() >= 2;
    if !(big || digit) || !line.chars().any(char::is_lowercase) {
        return None;
    }
    let stem = typed.strip_suffix('s').filter(|s| !s.chars().any(char::is_lowercase));
    Some(stem.unwrap_or(typed).to_string())
}

/// What an expansion says besides the name: "Name (gloss)", "Name, a kind of …".
pub(super) fn parts(rest: &str) -> (String, Option<String>) {
    let rest = rest.trim_end_matches('.');
    if let Some(open) = rest.strip_suffix(')').and_then(|r| r.rfind(" (")) {
        let gloss = &rest[open + 2..rest.len() - 1];
        // "Inexpensive (or Independent) Disks" is part of the name; a gloss comes at the end.
        if gloss.contains(' ') {
            return (rest[..open].to_string(), Some(gloss.to_string()));
        }
    }
    let at = ["; ", ": ", ", a ", ", an ", ", the "].iter().filter_map(|e| rest.find(e)).min();
    at.map_or((rest.to_string(), None), |i| (rest[..i].to_string(), Some(rest[i + 2..].to_string())))
}

/// "a", "a or b", "a, b, or c".
pub(super) fn either(all: &[String]) -> String {
    match all {
        [one] => one.clone(),
        [a, b] => format!("{a} or {b}"),
        _ => format!("{}, or {}", all[..all.len() - 1].join(", "), all[all.len() - 1]),
    }
}
