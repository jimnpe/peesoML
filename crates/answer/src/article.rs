//! The article the user gave a thing, said back with it: "what is a firewall used for?" → "A
//! firewall is used for …", "where is the Eiffel Tower?" → "The Eiffel Tower can be found in …".
//! A thing named without one stays without: "what is soap used for?" → "Soap is used for …".

use understand::text::words;

use crate::templates::capitalise;

/// The article right before `x` in the question.
fn typed_with(line: &str, x: &str) -> Option<&'static str> {
    let (w, x) = (words(line), words(x));
    let at = (1..w.len()).find(|&i| !x.is_empty() && w[i..].starts_with(&x))?;
    ["a", "an", "the"].into_iter().find(|a| *a == w[at - 1])
}

/// `text` with the question's article before its subject `x`, where a sentence starts with it or
/// says what it is ("I don't know what a zorb is").
pub(crate) fn with_article(text: &str, line: &str, x: &str) -> String {
    let Some(article) = typed_with(line, x) else { return text.to_string() };
    let article = if article == "the" { "the" } else { crate::inherit::article(x) };
    let mut out = String::new();
    let mut rest = text;
    let low = |s: &str| s.to_lowercase();
    loop {
        // The next place the subject may stand at: the start, after a full stop or a comma, "what".
        let starts = out.is_empty() || [". ", ": ", ", ", "what "].iter().any(|e| out.ends_with(e));
        let head = rest.get(..x.len()).filter(|h| low(h) == low(x));
        if let Some(head) = head.filter(|_| starts && rest[x.len()..].starts_with(' ')) {
            let first = out.is_empty() || out.ends_with(". ") || out.ends_with(": ");
            // "Firewall" only has its capital from the start of the sentence.
            let plain = capitalise(x) == head;
            let head = if plain && x != head { x } else { head };
            out += &format!("{} {head}", if first { capitalise(article) } else { article.to_string() });
            rest = &rest[x.len()..];
            continue;
        }
        let Some(c) = rest.chars().next() else { return out };
        out.push(c);
        rest = &rest[c.len_utf8()..];
    }
}

#[cfg(test)]
mod tests {
    use super::with_article;

    #[test]
    fn says_the_article_back() {
        assert_eq!(with_article("Zorb is used for rolling.", "what is a zorb used for?", "zorb"), "A zorb is used for rolling.");
        assert_eq!(with_article("Dax tower can be found in Wugville.", "Where is the Dax Tower?", "dax tower"), "The dax tower can be found in Wugville.");
        assert_eq!(with_article("I don't know what wug is. All I have is this: Wug can sing.", "what is a wug?", "wug"), "I don't know what a wug is. All I have is this: A wug can sing.");
        assert_eq!(with_article("As a tool, axe is probably used for work.", "what is an axe used for", "axe"), "As a tool, an axe is probably used for work.");
        for (text, line) in [("Soap is used for washing.", "what is soap used for?"), ("“soap” means: x.", "what is a soap?"), ("Soapbox is a box.", "what is a soap?")] {
            assert_eq!(with_article(text, line, "soap"), text);
        }
    }
}
