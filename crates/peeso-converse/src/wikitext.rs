//! Reading the Simple English Wikipedia dump (`simplewiki-…-pages-articles.xml.bz2`, unpacked
//! by `bzcat` onto stdin): one article at a time, and its lead paragraph as plain text. Only
//! articles (namespace 0) that are not redirects or disambiguation pages are kept.

use std::io::{self, BufRead};

pub struct Article {
    pub title: String,
    /// Plain text of the lead section (before the first heading).
    pub lead: String,
}

fn unescape(s: &str) -> String {
    s.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&#039;", "'").replace("&nbsp;", " ").replace("&amp;", "&")
}

/// Drops every `open … close` span, nested ones included.
fn drop_nested(s: &str, open: &str, close: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut depth = 0usize;
    let mut i = 0;
    while i < s.len() {
        if s[i..].starts_with(open) {
            depth += 1;
            i += open.len();
        } else if depth > 0 && s[i..].starts_with(close) {
            depth -= 1;
            i += close.len();
        } else {
            let c = s[i..].chars().next().unwrap_or(' ');
            if depth == 0 {
                out.push(c);
            }
            i += c.len_utf8();
        }
    }
    out
}

/// The byte length of the balanced `[[ … ]]` span at the start of `s`.
fn balanced_end(s: &str) -> Option<usize> {
    let mut depth = 0usize;
    let mut i = 0;
    while i < s.len() {
        if s[i..].starts_with("[[") {
            depth += 1;
            i += 2;
        } else if s[i..].starts_with("]]") {
            depth = depth.checked_sub(1)?;
            i += 2;
            if depth == 0 {
                return Some(i);
            }
        } else {
            i += s[i..].chars().next().map_or(1, char::len_utf8);
        }
    }
    None
}

/// Removes `<tag …>…</tag>` for refs and comments, then any other tag.
fn drop_tags(s: &str) -> String {
    let mut t = drop_nested(s, "<!--", "-->");
    for tag in ["ref", "math", "gallery", "timeline", "score"] {
        while let Some(a) = t.find(&format!("<{tag}")) {
            let rest = &t[a..];
            let end = match (rest.find("/>"), rest.find(&format!("</{tag}>"))) {
                (Some(sc), Some(cl)) if sc < rest.find('>').unwrap_or(usize::MAX) + 1 && sc < cl => sc + 2,
                (_, Some(cl)) => cl + tag.len() + 3,
                (Some(sc), None) => sc + 2,
                _ => rest.len(),
            };
            t.replace_range(a..a + end, "");
        }
    }
    drop_nested(&t, "<", ">")
}

/// `[[target|shown]]` → shown, `[[target]]` → target; files and categories dropped.
fn links(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(a) = rest.find("[[") {
        out.push_str(&rest[..a]);
        let Some(b) = rest[a..].find("]]") else {
            rest = &rest[a + 2..];
            continue;
        };
        let inner = &rest[a + 2..a + b];
        if !inner.contains(':') {
            out.push_str(inner.rsplit('|').next().unwrap_or(""));
        }
        rest = &rest[a + b + 2..];
    }
    out.push_str(rest);
    out
}

/// `[http://… shown]` → shown.
fn external(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(a) = rest.find("[http") {
        out.push_str(&rest[..a]);
        let Some(b) = rest[a..].find(']') else { break };
        out.push_str(rest[a + 1..a + b].split_once(' ').map_or("", |x| x.1));
        rest = &rest[a + b + 1..];
    }
    out.push_str(rest);
    out
}

/// The lead of an article's wikitext as plain text, one paragraph per line.
pub fn lead_text(wikitext: &str) -> String {
    let head = wikitext.split("\n==").next().unwrap_or("");
    let t = drop_tags(head);
    let t = drop_nested(&t, "{{", "}}");
    let t = drop_nested(&t, "{|", "|}");
    // Files and images can hold links in their captions: drop them whole first.
    let t = ["[[File:", "[[Image:", "[[file:", "[[image:"].iter().fold(t, |t, p| {
        let mut t = t;
        while let Some(a) = t.find(p) {
            let end = balanced_end(&t[a..]).map_or(t.len(), |e| a + e);
            t.replace_range(a..end, "");
        }
        t
    });
    let t = external(&links(&t)).replace("'''", "").replace("''", "");
    t.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with(['*', '#', ':', ';', '|', '!'])).collect::<Vec<_>>().join("\n")
}

/// Disambiguation and list pages have no single subject.
fn skip(title: &str, text: &str) -> bool {
    let low = text.to_lowercase();
    title.contains(':') || title.starts_with("List of") || low.contains("{{disambig") || low.contains("{{disambiguation") || low.contains("{{dab") || low.starts_with("#redirect")
}

/// Calls `each` for every kept article in the dump.
pub fn articles(input: impl BufRead, mut each: impl FnMut(Article)) -> io::Result<u64> {
    let (mut title, mut ns, mut redirect, mut text, mut in_text) = (String::new(), String::new(), false, String::new(), false);
    let mut seen = 0u64;
    for line in input.lines() {
        let line = line?;
        let l = line.trim_start();
        if in_text {
            match line.find("</text>") {
                Some(end) => {
                    text.push_str(&line[..end]);
                    in_text = false;
                }
                None => {
                    text.push_str(&line);
                    text.push('\n');
                }
            }
            continue;
        }
        if let Some(t) = l.strip_prefix("<title>") {
            title = unescape(t.trim_end_matches("</title>"));
            (ns, redirect, text) = (String::new(), false, String::new());
        } else if let Some(n) = l.strip_prefix("<ns>") {
            ns = n.trim_end_matches("</ns>").to_string();
        } else if l.starts_with("<redirect") {
            redirect = true;
        } else if l.starts_with("<text") {
            let body = l.split_once('>').map_or("", |x| x.1);
            if l.ends_with("/>") {
                continue;
            }
            match body.find("</text>") {
                Some(end) => text.push_str(&body[..end]),
                None => {
                    text.push_str(body);
                    text.push('\n');
                    in_text = true;
                }
            }
        } else if l.starts_with("</page>") {
            seen += 1;
            let raw = unescape(&text);
            if ns == "0" && !redirect && !skip(&title, &raw) {
                each(Article { title: title.clone(), lead: lead_text(&raw) });
            }
        }
    }
    Ok(seen)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_wikitext_to_the_lead() {
        let w = "{{Infobox|a={{b}}}}\n[[File:X.jpg|thumb|A [[cat]]]]\nA '''[[firewall (computing)|firewall]]''' is a [[network]] security system.<ref name=\"a\">x</ref><ref name=b/> It filters [http://x.org traffic].\n== History ==\nOld.";
        assert_eq!(lead_text(w), "A firewall is a network security system. It filters traffic.");
        let dump = "<page>\n<title>Firewall</title>\n<ns>0</ns>\n<text bytes=\"1\">A '''firewall''' is a system.\n== See ==</text>\n</page>\n<page>\n<title>Fw</title>\n<ns>0</ns>\n<redirect title=\"Firewall\" />\n<text>#REDIRECT [[Firewall]]</text>\n</page>\n";
        let mut got = Vec::new();
        assert_eq!(articles(dump.as_bytes(), |a| got.push((a.title, a.lead))).unwrap(), 2);
        assert_eq!(got, [("Firewall".to_string(), "A firewall is a system.".to_string())]);
    }
}
