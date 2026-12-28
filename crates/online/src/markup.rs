//! Just enough of HTML to read a table: find an element and where it ends, drop what the page
//! hides, and turn the rest into lines of text. Made for Wikipedia's own pages, which are
//! regular; anything it can't make out gives nothing rather than a guess.

/// The tag name of the tag starting at `at` (just after `<`), in lower case, and whether it closes.
fn tag_at(html: &str, at: usize) -> Option<(String, bool)> {
    let rest = &html[at..];
    let (closing, rest) = rest.strip_prefix('/').map_or((false, rest), |r| (true, r));
    let name: String = rest.chars().take_while(|c| c.is_ascii_alphanumeric()).collect();
    (!name.is_empty()).then(|| (name.to_ascii_lowercase(), closing))
}

/// Where the element whose open tag starts at `open` ends: just past its closing tag, counting
/// elements of the same name inside it.
pub fn element_end(html: &str, open: usize) -> Option<usize> {
    let (name, _) = tag_at(html, open + 1)?;
    let head = open + html[open..].find('>')? + 1;
    if html[..head].ends_with("/>") {
        return Some(head);
    }
    let mut depth = 1;
    let mut at = head;
    while let Some(i) = html[at..].find('<') {
        let i = at + i;
        if let Some((n, closing)) = tag_at(html, i + 1)
            && n == name
        {
            let end = i + html[i..].find('>')? + 1;
            if closing {
                depth -= 1;
                if depth == 0 {
                    return Some(end);
                }
            } else if !html[..end].ends_with("/>") {
                depth += 1;
            }
            at = end;
            continue;
        }
        at = i + 1;
    }
    None
}

/// Whether an open tag hides what is inside, or holds what isn't text: hidden or not-printed
/// spans ("139 years ago", "(1887-01-28)"), footnote marks, styles and scripts.
fn hidden(tag: &str, name: &str) -> bool {
    let t = tag.to_ascii_lowercase();
    ["sup", "style", "script"].contains(&name) || t.contains("display:none") || t.contains("display: none") || t.contains("noprint") || t.contains("sortkey")
}

/// `&nbsp;`, `&amp;`, `&#8211;` and the like.
fn entities(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out += &rest[..i];
        rest = &rest[i..];
        let end = rest.find(';').filter(|&e| e <= 10);
        let named = end.map(|e| &rest[1..e]);
        let c = match named {
            Some("nbsp") => Some(' '),
            Some("amp") => Some('&'),
            Some("lt") => Some('<'),
            Some("gt") => Some('>'),
            Some("quot") => Some('"'),
            Some("apos") => Some('\''),
            Some("ndash") => Some('–'),
            Some("mdash") => Some('—'),
            Some(n) if n.starts_with("#x") => u32::from_str_radix(&n[2..], 16).ok().and_then(char::from_u32),
            Some(n) if n.starts_with('#') => n[1..].parse().ok().and_then(char::from_u32),
            _ => None,
        };
        match (c, end) {
            (Some(c), Some(e)) => {
                out.push(c);
                rest = &rest[e + 1..];
            }
            _ => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out + rest
}

/// The text of an HTML fragment as lines: a break, a list item, a paragraph or a block ends a
/// line; what is hidden is left out; spaces are tidied.
pub fn lines(html: &str) -> Vec<String> {
    let mut text = String::new();
    let mut at = 0;
    while let Some(i) = html[at..].find('<') {
        let i = at + i;
        text += &html[at..i];
        let Some(close) = html[i..].find('>').map(|c| i + c + 1) else { break };
        let tag = &html[i..close];
        at = close;
        let Some((name, closing)) = tag_at(html, i + 1) else { continue };
        if !closing && hidden(tag, &name) {
            at = element_end(html, i).unwrap_or(close);
            continue;
        }
        if name == "br" || closing && ["li", "p", "div", "tr", "dd"].contains(&name.as_str()) {
            text.push('\n');
        }
    }
    text += &html[at..];
    entities(&text).lines().map(|l| l.split_whitespace().collect::<Vec<_>>().join(" ")).filter(|l| !l.is_empty()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_without_what_the_page_hides() {
        let cell = r##"28<span typeof="mw:Entity">&nbsp;</span>January 1887<span class="noprint">; 139 years ago</span><span style="display:none"> (<span class="bday">1887-01-28</span>)</span><sup class="reference"><a href="#c">[1]</a></sup>"##;
        assert_eq!(lines(cell), ["28 January 1887"]);
        assert_eq!(lines("1833 (village)<br/>1851 (city)"), ["1833 (village)", "1851 (city)"]);
        assert_eq!(lines("<ul><li><a>Ada Blick</a></li> <li>Bo Dax</li></ul>"), ["Ada Blick", "Bo Dax"]);
        let html = "<table><tr><td><table><tr><td>in</td></tr></table></td></tr></table> after";
        assert_eq!(&html[..element_end(html, 0).unwrap()], &html[..html.len() - 6]);
        assert_eq!(entities("Wug &amp; Dax &#8211; &#x41;"), "Wug & Dax – A");
    }
}
