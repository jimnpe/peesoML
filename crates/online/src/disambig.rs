//! Disambiguation pages ("Firewall may refer to: …"): detected from the page's own markers,
//! and one listed link is followed only when its wording matches the words of the dominant
//! sense or of the question; otherwise the answer stays "I don't know". No model: word overlap.

use std::collections::HashSet;

/// Is this HTML a Wikipedia or ArchWiki disambiguation page?
pub fn is_disambiguation(html: &str) -> bool {
    html.contains("id=\"disambigbox\"") || html.contains("dmbox-disambig") || html.contains("Category:Disambiguation_pages") || html.contains("title=\"Category:Disambiguation")
}

/// A link the page lists: where it goes and the words around it.
#[derive(Clone, Debug, PartialEq)]
pub struct Listed {
    pub url: String,
    pub title: String,
    pub wording: String,
}

fn strip_tags(s: &str) -> String {
    let mut out = String::new();
    let mut tag = false;
    for c in s.chars() {
        match c {
            '<' => tag = true,
            '>' => tag = false,
            _ if !tag => out.push(c),
            _ => {}
        }
    }
    out.replace("&amp;", "&").replace("&#39;", "'").replace("&quot;", "\"").split_whitespace().collect::<Vec<_>>().join(" ")
}

fn attr<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let at = tag.find(&format!("{name}=\""))? + name.len() + 2;
    tag[at..].find('"').map(|end| &tag[at..at + end])
}

/// The list items of the page's content that start with an article link (same site).
pub fn listed(html: &str, site: &str) -> Vec<Listed> {
    let start = html.find("may refer to").or_else(|| html.find("id=\"mw-content-text\"")).unwrap_or(0);
    let end = html[start..].find("id=\"disambigbox\"").or_else(|| html[start..].find("class=\"printfooter\"")).map_or(html.len(), |e| start + e);
    let body = &html[start..end];
    let mut out = Vec::new();
    for item in body.split("<li").skip(1) {
        let item = item.split("</li>").next().unwrap_or("");
        let item = &item[item.find('>').map_or(0, |i| i + 1)..];
        // Only items that begin with their link (the meaning's own article).
        let Some(a) = item.trim_start().strip_prefix("<a ") else { continue };
        let tag = &a[..a.find('>').unwrap_or(a.len())];
        let (Some(href), Some(title)) = (attr(tag, "href"), attr(tag, "title")) else { continue };
        let url = if href.starts_with("http") { href.to_string() } else { format!("{site}{href}") };
        if !url.starts_with(site) || [":", "#", "action="].iter().any(|bad| url[site.len()..].contains(bad)) || url.contains("redlink") {
            continue;
        }
        out.push(Listed { url, title: title.to_string(), wording: strip_tags(item) });
    }
    out
}

const STOP: &[&str] = &["the", "and", "for", "with", "from", "that", "this", "which", "are", "was", "its", "also", "known", "other", "part", "rest", "where", "who", "used", "designed"];

/// Content words, crudely stemmed (a plural's final "s" dropped), for overlap only.
pub fn words(text: &str) -> HashSet<String> {
    text.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.len() >= 3 && !STOP.contains(w))
        .map(|w| if w.len() > 4 { w.trim_end_matches('s').to_string() } else { w.to_string() })
        .collect()
}

/// The listed link whose wording shares the most words with `context` (the concept's own
/// words left out). `None` when nothing shares a word or two links tie for the most.
pub fn choose<'a>(links: &'a [Listed], context: &HashSet<String>, concept: &str) -> Option<(&'a Listed, usize)> {
    let own = words(concept);
    let mut scored: Vec<(usize, &Listed)> = links.iter().map(|l| (words(&l.wording).iter().filter(|w| !own.contains(*w) && context.contains(*w)).count(), l)).collect();
    scored.sort_by_key(|s| std::cmp::Reverse(s.0));
    match scored.as_slice() {
        [(best, l), rest @ ..] if *best > 0 && rest.first().is_none_or(|r| r.0 < *best) => Some((l, *best)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAGE: &str = r#"<div id="mw-content-text"><p><b>Firewall</b> may refer to:</p><ul><li id="a"><a rel="mw:WikiLink" href="https://en.wikipedia.org/wiki/Firewall_(computing)" title="Firewall (computing)">Firewall (computing)</a>, a technological barrier designed to prevent unwanted communications between computer networks or hosts</li><li><a href="/wiki/Firewall_(construction)" title="Firewall (construction)">Firewall (construction)</a>, a barrier inside a building, designed to limit the spread of fire</li><li>Firewall (politics), also known as <a href="/wiki/Cordon" title="Cordon">cordon</a></li></ul><div id="disambigbox"></div>"#;

    #[test]
    fn detects_lists_and_chooses() {
        assert!(is_disambiguation(PAGE));
        let l = listed(PAGE, "https://en.wikipedia.org");
        assert_eq!(l.len(), 2);
        assert_eq!(l[1].url, "https://en.wikipedia.org/wiki/Firewall_(construction)");
        let ctx = words("network security system computer");
        assert_eq!(choose(&l, &ctx, "firewall").map(|c| c.0.title.as_str()), Some("Firewall (computing)"));
        assert!(choose(&l, &words("music"), "firewall").is_none());
        assert!(choose(&l, &words("barrier"), "firewall").is_none(), "a tie chooses nothing");
    }
}
