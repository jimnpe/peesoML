//! Lead-sentence extraction, for Wikipedia and ArchWiki pages only: the subject is the page
//! title (cleaned up), and only the first 2 sentences of the main text are read. Four cues
//! ("is a/an", "is used for/to", "requires/needs", "can cause") take the title as subject;
//! the object is the full noun phrase after the cue, up to the first comma, "that", "which",
//! "developed by" (or another participle that says more of it, "owned by", "formed in") or the end of the sentence. Other sites give no facts: they have no
//! reliable subject.

use storage_mmap::Relation;

use crate::patterns::{sentences, tokens};

/// Sentences read from the start of the main text.
pub const LEAD_SENTENCES: usize = 2;

/// Sites whose page title names the page's subject.
pub fn lead_site(url: &str) -> bool {
    let host = url.split("://").nth(1).unwrap_or("").split(['/', '?', '#', ':']).next().unwrap_or("").to_lowercase();
    host.ends_with(".wikipedia.org") || host == "wiki.archlinux.org"
}

/// The subject a page title names: site suffix and any bracketed disambiguation removed,
/// ArchWiki's sub-page slash read as a space, lower case.
pub fn clean_title(title: &str) -> Option<String> {
    let mut t = title.trim();
    for suffix in [" - Wikipedia", " – Wikipedia", " - ArchWiki", " – ArchWiki"] {
        t = t.strip_suffix(suffix).unwrap_or(t);
    }
    let mut out = String::new();
    let mut depth = 0usize;
    for c in t.chars() {
        match c {
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            '/' | '_' if depth == 0 => out.push(' '),
            _ if depth == 0 => out.push(c),
            _ => {}
        }
    }
    let s = out.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
    (!s.is_empty()).then_some(s)
}

/// Lines that come before the article proper (hatnotes) and are not lead sentences.
fn hatnote(s: &str) -> bool {
    let l = s.to_lowercase();
    ["this article is about", "for other uses", "not to be confused", "main article", "see also", "related articles", "for the "]
        .iter()
        .any(|p| l.starts_with(p))
        || l.contains("redirects here")
}

/// A main-text line without citation marks ("[1]", "[note 2]") or a leading list dash;
/// `None` for table rows (infoboxes come before the lead).
fn clean_line(line: &str) -> Option<String> {
    let l = line.trim();
    if l.starts_with('|') {
        return None;
    }
    let l = l.trim_start_matches(['-', '*', '•']).trim_start();
    let mut out = String::new();
    let mut rest = l;
    while let Some(open) = rest.find('[') {
        out.push_str(&rest[..open]);
        match rest[open..].find(']') {
            Some(close) if close <= 16 => rest = &rest[open + close + 1..],
            _ => {
                out.push('[');
                rest = &rest[open + 1..];
            }
        }
    }
    out.push_str(rest);
    Some(out)
}

/// The first `LEAD_SENTENCES` sentences of a main text: table rows, hatnotes and citation
/// marks left out.
pub fn lead(text: &str) -> Vec<String> {
    opening(text, LEAD_SENTENCES)
}

/// The first `n` sentences of a main text, read as `lead` reads them.
pub fn opening(text: &str, n: usize) -> Vec<String> {
    let body: String = text.lines().filter_map(clean_line).collect::<Vec<_>>().join("\n");
    sentences(&body).into_iter().filter(|s| !hatnote(s) && s.split_whitespace().count() >= 4).take(n).collect()
}

/// A lead fact before it gets its subject: relation, object phrase as the page writes it, rule.
#[derive(Clone, Debug, PartialEq)]
pub struct LeadFact {
    pub relation: Relation,
    pub object: String,
    pub rule: &'static str,
}

/// Words a cut object phrase must not end with.
const TRAILING: &[&str] = &["in", "of", "on", "at", "by", "for", "to", "with", "from", "and", "or", "as", "into", "through", "via", "the", "a", "an"];

/// The object phrase from token `start`: up to a comma, "that", "which", "developed by" or the
/// end of the sentence, or a participle that says more of it ("owned by", "formed in"); bracketed asides are left out and a leading article is dropped.
fn object(t: &[String], start: usize) -> Option<String> {
    let mut words: Vec<String> = Vec::new();
    let mut depth = 0usize;
    for (i, tok) in t.iter().enumerate().skip(start) {
        let low = tok.to_lowercase();
        match low.as_str() {
            "(" | "[" => depth += 1,
            ")" | "]" => depth = depth.saturating_sub(1),
            _ if depth > 0 => {}
            "," | "." | ";" | ":" | "!" | "?" | "that" | "which" => break,
            // "a band formed in Claremont", "a service owned by Meta": what it is ends there.
            "developed" | "formed" | "founded" | "owned" | "based" | "located" | "headquartered" | "created" | "established" | "operated" | "known" | "launched" | "made" | "published" | "produced"
                if t.get(i + 1).is_some_and(|n| ["by", "in", "on", "at", "as", "from"].contains(&n.to_lowercase().as_str())) => break,
            _ if low.chars().next().is_some_and(char::is_alphanumeric) => words.push(tok.clone()),
            _ => {}
        }
    }
    if words.first().is_some_and(|w| matches!(w.to_lowercase().as_str(), "a" | "an" | "the")) {
        words.remove(0);
    }
    // A phrase cut before "in which", "by whom"… keeps no dangling preposition or conjunction.
    while words.last().is_some_and(|w| TRAILING.contains(&w.to_lowercase().as_str())) {
        words.pop();
    }
    (!words.is_empty()).then(|| words.join(" "))
}

/// The first hit of each cue in one lead sentence.
pub fn lead_facts(sentence: &str) -> Vec<LeadFact> {
    let t = tokens(sentence);
    let low: Vec<String> = t.iter().map(|w| w.to_lowercase()).collect();
    let w = |i: usize| low.get(i).map_or("", String::as_str);
    let mut out: Vec<LeadFact> = Vec::new();
    let mut push = |relation, start: usize, rule| {
        if out.iter().any(|f| f.rule == rule) {
            return;
        }
        if let Some(object) = object(&t, start) {
            out.push(LeadFact { relation, object, rule });
        }
    };
    for i in 0..t.len() {
        let negated = i > 0 && matches!(w(i - 1), "not" | "never");
        match w(i) {
            "is" | "are" if matches!(w(i + 1), "a" | "an") => push(Relation::IsA, i + 2, "lead: is a/an"),
            "used" if i > 0 && matches!(w(i - 1), "is" | "are") && matches!(w(i + 1), "for" | "to") => {
                push(Relation::UsedFor, i + 2, "lead: is used for/to")
            }
            "requires" | "needs" | "require" | "need" if !negated && w(i + 1) != "to" => push(Relation::HasPrerequisite, i + 1, "lead: requires/needs"),
            "cause" if i > 0 && w(i - 1) == "can" => push(Relation::Causes, i + 1, "lead: can cause"),
            _ => {}
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn titles_and_objects() {
        assert_eq!(clean_title("Trojan horse (computing) - Wikipedia").as_deref(), Some("trojan horse"));
        assert_eq!(clean_title("systemd/Journal").as_deref(), Some("systemd journal"));
        let f = lead_facts("Btrfs (B-tree FS) is a modern copy-on-write file system for Linux, aimed at fault tolerance.");
        assert_eq!(f, [LeadFact { relation: Relation::IsA, object: "modern copy-on-write file system for Linux".into(), rule: "lead: is a/an" }]);
        let f = lead_facts("Systemd is a suite of basic building blocks developed by many people.");
        assert_eq!(f[0].object, "suite of basic building blocks");
        let f = lead_facts("It is used to manage network connections that change.");
        assert_eq!((f[0].relation, f[0].object.as_str()), (Relation::UsedFor, "manage network connections"));
        assert!(lead_facts("Btrfs is not a toy and does not need to be.").is_empty());
        assert_eq!(lead("| Infobox | x |\n- A computer worm is a program.[1] It spreads.[2][3] Over networks it goes."), ["A computer worm is a program.", "Over networks it goes."]);
        assert_eq!(lead_facts("A DoS attack is a cyberattack in which the perpetrator floods.")[0].object, "cyberattack");
        assert!(lead("For other uses, see Btrfs (disambiguation).\nBtrfs is a file system.\nIt is fast and safe today.\nMore text here too.").len() == 2);
    }
}
