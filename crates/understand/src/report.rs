//! "Report this": the commands about reports of bad replies. A line counts only when all of it,
//! up to a note after a colon or the like, is the command, so "how do I report a scam?" and
//! "report this to the police" are not.

use crate::shape::fit;
use crate::text::words;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    /// Report the last reply: the whole chat with it, and a note.
    Make { whole: bool, note: String },
    List,
    Show(String),
    Delete(String),
}

/// Where a note may start.
const NOTE: [&str; 9] = [":", ";", " - ", " – ", " — ", ", ", ". ", "! ", " because "];
const POLITE: [&str; 9] = ["please", "[hey] peeso", "ok|okay|hey|yes|no|so|well", "can|could|will|would you [please]", "can|could|may i [please]", "i want|wish|need to", "i would like to", "let me|us", "i [will|must]"];
const THIS: [&str; 5] = [
    "report|flag this|that|it",
    "report|flag [this|that|the|your|a] [very] [last|latest|previous|above|bad|wrong|incorrect|strange|odd] reply|answer|response",
    "report|flag [this|that|the|your] [last|latest|previous|above|bad|wrong|incorrect] message",
    "make|save|file|send a report of|about|on|for this|that",
    "make|save|file a report of|about|on|for this|that|the|your [last|latest|previous|bad|wrong] reply|answer|response",
];
const WHOLE: [&str; 2] = ["report|flag this|that|the|our [whole|entire|full|complete] chat|conversation", "make|save|file a report of|about|on this|that|the|our [whole|entire|full|complete] chat|conversation"];
const LIST: [&str; 4] = ["show|list|see|view|open|display [me] [all] [of] my|the [saved] reports", "show|list me|all [my|the] reports", "list|show reports", "what|which reports do|have i have|made|make|saved"];

/// The command, without what is said around it out of politeness.
fn bare(line: &str) -> Vec<String> {
    let mut w = words(line);
    while w.len() > 1 && matches!(w.last().map(String::as_str), Some("please" | "now" | "thanks" | "peeso" | "then" | "too")) {
        w.pop();
    }
    'more: loop {
        for p in POLITE {
            // The longest start that is all politeness.
            if let Some(n) = (1..w.len().min(6)).rev().find(|n| fit(p, &w[..*n]).is_some()) {
                w.drain(..n);
                continue 'more;
            }
        }
        return w;
    }
}

fn id(words: &[String], verbs: &str) -> Option<String> {
    let (last, first) = words.split_last()?;
    let is_id = last.len() == 4 && last.bytes().all(|b| b.is_ascii_hexdigit());
    (is_id && fit(&format!("{verbs} [me] [the|my] report [number|id|called]"), first).is_some()).then(|| last.clone())
}

/// The command a line is, if it is one.
pub fn read(line: &str) -> Option<Command> {
    let line = line.trim();
    let any = |shapes: &[&str], w: &[String]| shapes.iter().any(|s| fit(s, w).is_some());
    let whole = bare(&line.replace('#', ""));
    if any(&LIST, &whole) {
        return Some(Command::List);
    }
    if let Some(id) = id(&whole, "show|read|open|view|see|display") {
        return Some(Command::Show(id));
    }
    if let Some(id) = id(&whole, "delete|remove|erase") {
        return Some(Command::Delete(id));
    }
    // The first place where the part before a mark is the command.
    let mut cuts: Vec<(usize, usize)> = NOTE.iter().flat_map(|m| line.match_indices(m).map(|(i, m)| (i, i + m.len()))).collect();
    cuts.push((line.len(), line.len()));
    cuts.sort_unstable();
    cuts.into_iter().find_map(|(end, note)| {
        let w = bare(&line[..end]);
        let whole = any(&WHOLE, &w);
        (whole || any(&THIS, &w)).then(|| Command::Make { whole, note: line[note..].trim().to_string() })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_commands() {
        let make = |l: &str, whole: bool, note: &str| assert_eq!(read(l), Some(Command::Make { whole, note: note.into() }), "{l}");
        for l in ["report this", "Report that reply.", "please report this answer", "Can you report that?", "report the last reply", "flag this reply", "ok, report this please", "I'd like to report that answer", "report your last answer", "report it!"] {
            make(l, false, "");
        }
        make("report this: it got the date wrong", false, "it got the date wrong");
        make("Report that reply, it's the wrong Paris", false, "it's the wrong Paris");
        make("report this because Madrid is written small", false, "Madrid is written small");
        make("report this whole chat", true, "");
        make("please report the entire conversation: all of it was odd", true, "all of it was odd");
        assert_eq!(read("show my reports"), Some(Command::List));
        assert_eq!(read("What reports do I have?"), Some(Command::List));
        assert_eq!(read("delete report 7f3a"), Some(Command::Delete("7f3a".into())));
        assert_eq!(read("Please show me report #7F3A"), Some(Command::Show("7f3a".into())));
    }

    #[test]
    fn a_question_about_reporting_is_none() {
        for l in ["how do I report a scam?", "report this to the police", "should I report this?", "what is a report?", "report a bug", "write a report about this", "who do I report it to?", "report on the weather", "flag this email as spam", "how do I report this", "delete report summary", "what does report mean?", "report the following numbers: 1, 2", "this report, is it good?", "show me the reports of my team", "report that the bridge is closed", ""] {
            assert_eq!(read(l), None, "{l}");
        }
    }
}
