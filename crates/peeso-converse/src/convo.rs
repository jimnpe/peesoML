//! Short social replies from OpenAssistant oasst1 (Apache-2.0; the `ready` messages export,
//! gunzipped onto stdin): an English user turn that is only a greeting, thanks, goodbye or a
//! frustrated sigh, and the assistant's reply to it, cut to its first one or two sentences.
//!
//! Kept only when the reply could be ours: no talk of being an AI or a model, no names or
//! numbers, no feelings about the user ("I missed you", "I'm always here for you"), no
//! questions about the user's life ("how was your day?"), and nothing that tries to keep
//! them talking ("is there anything else …?"). A question is kept only when it offers help with
//! a task.

use std::collections::HashMap;
use std::io::{self, BufRead};

use serde_json::Value;

use crate::frame::{Frame, ReplyType};

pub const GREETINGS: [&str; 12] = ["hi", "hello", "hey", "hiya", "howdy", "yo", "good morning", "good afternoon", "good evening", "greetings", "hi there", "hello there"];
const THANKS: [&str; 6] = ["thank", "thanks", "thx", "ty", "cheers", "appreciate"];
const BYE: [&str; 6] = ["bye", "goodbye", "see you", "good night", "see ya", "farewell"];
const SIGHS: [&str; 7] = ["ugh", "argh", "frustrated", "frustrating", "annoyed", "fed up", "so tired of"];

/// Phrases a reply must not contain (case aside). Each is either about being a model, about
/// the user rather than the task, or an attempt to keep the conversation going.
const BANNED: [&str; 50] = [
    "language model", " ai ", " ai.", " ai,", "an ai", "assistant", "chatbot", "bot ", "openassistant", "open assistant", "laion",
    "as an", "i am a ", "i'm a ", "my name", "miss you", "missed you", "lonely", "always here", "here for you", "love",
    "feel", "friend", "keep chatting", "chat more", "talk more", "keep talking", "stay", "don't go", "come back",
    "how are you", "how was your", "how is your", "how's your", "your day", "about yourself", "tell me more", "anything else you'd like to talk",
    "http", "@", "anything else", "any other", "any more", "further", "i am here", "i'm here", "response", "sleep",
    "access to", "thorough",
];

fn normal(s: &str) -> String {
    let t: String = s.to_lowercase().chars().map(|c| if c.is_alphanumeric() || c == '\'' { c } else { ' ' }).collect();
    t.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn has_phrase(t: &str, list: &[&str]) -> bool {
    let padded = format!(" {t} ");
    list.iter().any(|p| padded.contains(&format!(" {p} ")) || (p.ends_with('k') && padded.contains(&format!(" {p}"))))
}

/// What a short user turn is, if it is only social.
pub fn kind(prompt: &str) -> Option<ReplyType> {
    let t = normal(prompt);
    let n = t.split(' ').count();
    if n > 8 || t.is_empty() {
        return None;
    }
    if has_phrase(&t, &SIGHS) {
        return Some(ReplyType::Sympathy);
    }
    if has_phrase(&t, &THANKS) {
        return Some(ReplyType::Thanks);
    }
    if has_phrase(&t, &BYE) {
        return Some(ReplyType::Farewell);
    }
    let greeting = GREETINGS.iter().any(|g| t == *g || t.starts_with(&format!("{g} ")));
    (greeting && n <= 4).then_some(ReplyType::Greeting)
}

/// The first one or two sentences of a reply, if they pass every rule above.
pub fn short_reply(text: &str) -> Option<String> {
    if !text.is_ascii() {
        return None;
    }
    let sentences: Vec<&str> = text.trim().split_inclusive(['.', '!', '?']).collect();
    let mut out: Vec<String> = Vec::new();
    for s in sentences.iter().map(|s| s.trim()).filter(|s| !s.is_empty()).take(2) {
        out.push(s.to_string());
        if out.join(" ").split_whitespace().count() > 12 {
            break;
        }
    }
    let reply = out.join(" ");
    let words: Vec<&str> = reply.split_whitespace().collect();
    if words.is_empty() || words.len() > 14 || reply.chars().any(|c| c.is_ascii_digit() || "*#`[]():;\"<>{}|_~".contains(c)) {
        return None;
    }
    let low = format!(" {} ", reply.to_lowercase());
    if BANNED.iter().any(|b| low.contains(b)) {
        return None;
    }
    // No names: a capital is only allowed at a sentence start or on "I".
    let mut start = true;
    for w in &words {
        let cap = w.chars().next().is_some_and(char::is_uppercase);
        if cap && !start && !w.starts_with("I'") && *w != "I" {
            return None;
        }
        start = w.ends_with(['.', '!', '?']);
    }
    // Questions only when they offer help with a task.
    for s in reply.split_inclusive(['.', '!', '?']).filter(|s| s.trim_end().ends_with('?')) {
        let s = s.to_lowercase();
        if !["help", "know", "do for you", "work on", "look at", "need"].iter().any(|k| s.contains(k)) {
            return None;
        }
    }
    reply.ends_with(['.', '!', '?']).then_some(reply)
}

/// Counts of what was read and kept, for the report.
#[derive(Clone, Debug, Default)]
pub struct ConvoStats {
    pub messages: u64,
    pub social_prompts: u64,
    pub replies_seen: u64,
    pub kept: u64,
}

/// Social (frame, reply) pairs from the oasst1 messages export, duplicates removed.
pub fn read(input: impl BufRead) -> io::Result<(Vec<(Frame, String)>, ConvoStats)> {
    let mut stats = ConvoStats::default();
    let mut social: HashMap<String, ReplyType> = HashMap::new();
    let mut replies: Vec<(String, String, i64)> = Vec::new();
    for line in input.lines() {
        let line = line?;
        let Ok(m) = serde_json::from_str::<Value>(&line) else { continue };
        stats.messages += 1;
        if m["lang"] != "en" || m["deleted"] == true || m["review_result"] == false || m["synthetic"] == true {
            continue;
        }
        let id = m["message_id"].as_str().unwrap_or("").to_string();
        let text = m["text"].as_str().unwrap_or("");
        match m["role"].as_str() {
            Some("prompter") => {
                if let Some(k) = kind(text) {
                    stats.social_prompts += 1;
                    social.insert(id, k);
                }
            }
            Some("assistant") => {
                let parent = m["parent_id"].as_str().unwrap_or("").to_string();
                replies.push((parent, text.to_string(), m["rank"].as_i64().unwrap_or(0)));
            }
            _ => {}
        }
    }
    let mut out: Vec<(Frame, String)> = Vec::new();
    for (parent, text, rank) in replies {
        let Some(&k) = social.get(&parent) else { continue };
        stats.replies_seen += 1;
        if rank > 1 {
            continue;
        }
        if let Some(r) = short_reply(&text)
            && !out.iter().any(|(_, t)| t.eq_ignore_ascii_case(&r))
        {
            out.push((Frame::social(k), r));
        }
    }
    stats.kept = out.len() as u64;
    Ok((out, stats))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_only_replies_that_could_be_ours() {
        assert_eq!(kind("Hello!"), Some(ReplyType::Greeting));
        assert_eq!(kind("thanks a lot"), Some(ReplyType::Thanks));
        assert_eq!(kind("Hello, can you write me a poem about trees?"), None);
        assert_eq!(short_reply("Hello! What can I help you with?").as_deref(), Some("Hello! What can I help you with?"));
        assert_eq!(short_reply("You're welcome. Glad it worked."), Some("You're welcome. Glad it worked.".into()));
        assert!(short_reply("Hi! How was your day?").is_none(), "asks about the user");
        assert!(short_reply("As an AI language model, I can't.").is_none());
        assert!(short_reply("Hi Bob, nice to see you.").is_none(), "a name");
        assert!(short_reply("I missed you! Let's keep talking.").is_none());
    }
}
