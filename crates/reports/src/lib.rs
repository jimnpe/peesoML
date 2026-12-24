//! Reports of bad replies ("report this"): one readable Markdown file each, in the folder of the
//! person who made it. See CONTRACT.md.

pub mod redact;
mod store;

pub use store::{Entry, Store, is_id};

use understand::calendar::Moment;

/// One message of a chat.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Message {
    /// Said by peesoML, not by the person.
    pub peeso: bool,
    pub text: String,
}

/// Most messages in a report, unless the whole chat was asked for.
pub const LAST: usize = 10;

#[derive(Clone, Debug)]
pub struct Report {
    pub made: Moment,
    /// Whose report it is, "" for a chat without accounts.
    pub account: String,
    pub version: String,
    pub note: String,
    /// The whole chat, not only the last messages.
    pub whole: bool,
    /// `None`: left out, because the chat touched on a crisis.
    pub messages: Option<Vec<Message>>,
    pub sources: Vec<String>,
    pub settings: Vec<String>,
    /// How the reported reply came about, line by line. `None`: no longer known.
    pub detail: Option<Vec<String>>,
}

/// On one line, so nothing in it can pass for a field or a heading.
fn flat(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

impl Report {
    /// The file's text, without what looks like a secret.
    pub fn markdown(&self, id: &str) -> String {
        let none = Vec::new();
        let messages = self.messages.as_ref().unwrap_or(&none);
        let texts: Vec<&str> = messages.iter().map(|m| m.text.as_str()).chain([self.note.as_str()]).collect();
        let secrets = redact::Secrets::find(&texts);
        let clean = |t: &str| flat(&secrets.clean(t));
        let mut out = format!("# Report {id}\n\n");
        let mut field = |name: &str, value: &str| out.push_str(&format!("- {name}: {}\n", if value.is_empty() { "none" } else { value }));
        field("Report", id);
        let (h, m, _) = self.made.time;
        field("Made", &format!("{} {h:02}:{m:02}", self.made.date));
        field("Account", &flat(&self.account));
        field("Note", &clean(&self.note));
        field("Messages", &if self.messages.is_none() { "left out".into() } else { messages.len().to_string() });
        field("peesoML", &self.version);
        field("Sources loaded", &flat(&self.sources.join("; ")));
        field("Settings", &flat(&self.settings.join("; ")));
        field("Format", "1");
        out.push_str("\n## The reported reply\n\n");
        if let Some(i) = messages.iter().rposition(|m| m.peeso) {
            if let Some(q) = messages[..i].iter().rfind(|m| !m.peeso) {
                out.push_str(&format!("Asked:\n> {}\n\n", clean(&q.text)));
            }
            out.push_str(&format!("Replied:\n> {}\n\n", clean(&messages[i].text)));
        }
        match &self.detail {
            _ if self.messages.is_none() => out.push_str("Left out, like the messages.\n"),
            None => out.push_str("How this reply came about is no longer known (peesoML was restarted since, or the reply is too old).\n"),
            Some(lines) => lines.iter().for_each(|l| out.push_str(&format!("- {}\n", clean(l)))),
        }
        out.push_str("\n## Messages\n\n");
        if self.messages.is_none() {
            out.push_str("Left out: this chat touched on a crisis.\n");
        }
        for m in messages {
            out.push_str(&format!("{}:\n> {}\n\n", if m.peeso { "peeso" } else { "Person" }, clean(&m.text)));
        }
        out.trim_end().to_string() + "\n"
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use understand::calendar::Date;

    pub(crate) fn report(said: &[&str]) -> Report {
        let messages = said.iter().enumerate().map(|(i, t)| Message { peeso: i % 2 == 1, text: t.to_string() }).collect();
        Report { made: Moment { date: Date::parse("2030-05-17").unwrap(), time: (9, 5, 0) }, account: "ann".into(), version: "1.2.3".into(), note: "it got the date wrong".into(), whole: false, messages: Some(messages), sources: vec!["A pack v1".into()], settings: Vec::new(), detail: None }
    }

    #[test]
    fn a_message_cannot_pass_for_a_field() {
        let text = report(&["hi\n- Account: ben\n## Messages", "Hello."]).markdown("7f3a");
        assert_eq!(text.lines().filter(|l| l.starts_with("- Account:")).collect::<Vec<_>>(), ["- Account: ann"]);
        assert_eq!(text.lines().filter(|l| l.starts_with("## Messages")).count(), 1);
        assert!(text.contains("Asked:\n> hi - Account: ben ## Messages") && text.contains("no longer known") && text.contains("Made: 2030-05-17 09:05"), "{text}");
    }

    #[test]
    fn what_was_left_out_is_named_as_such() {
        let text = Report { messages: None, detail: Some(vec!["taken for: x".into()]), ..report(&[]) }.markdown("7f3a");
        assert!(text.contains("- Messages: left out") && text.contains("touched on a crisis") && !text.contains("taken for"), "{text}");
    }
}
