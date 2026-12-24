//! The OpenAI chat completions format, as far as it applies here: what is asked, and the
//! replies, whole or as a stream of events.
//!
//! - Only text is read. System messages, tools and sampling settings are accepted and have no
//!   effect: there is no language model to steer.
//! - `sources` is an extra field, which clients that don't know it skip.
//! - `usage` counts words: there are no tokens here.

use serde_json::{Value, json};

use crate::http::Bad;
use crate::{Answer, Asked, MODEL, Said};

/// A chat completions request.
#[derive(Debug, PartialEq, Eq)]
pub struct Request {
    pub asked: Asked,
    pub stream: bool,
    /// `stream_options.include_usage`.
    pub usage: bool,
}

/// A message's text on one line, as `chat` reads it. `None` when it holds something else too.
fn text(content: &Value) -> Option<String> {
    let whole = match content {
        Value::String(s) => s.clone(),
        Value::Array(parts) => parts.iter().map(|p| if p["type"] == "text" { p["text"].as_str() } else { None }).collect::<Option<Vec<_>>>()?.join(" "),
        _ => return None,
    };
    let plain: String = whole.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    Some(plain.split_whitespace().collect::<Vec<_>>().join(" "))
}

pub fn read(body: &[u8]) -> Result<Request, Bad> {
    let v: Value = serde_json::from_slice(body).map_err(|_| Bad(400, "the request is not valid JSON"))?;
    if v["model"].as_str().is_some_and(|m| m != MODEL) {
        return Err(Bad(404, "there is one model here: peeso"));
    }
    if v["n"].as_u64().is_some_and(|n| n != 1) {
        return Err(Bad(400, "peeso gives one answer: leave out n"));
    }
    let messages = v["messages"].as_array().ok_or(Bad(400, "messages is missing"))?;
    if messages.last().is_none_or(|m| m["role"] != "user") {
        return Err(Bad(400, "the last message must be the user's"));
    }
    // An earlier message that isn't text was refused then; it keeps its place.
    let both = messages.iter().filter(|m| m["role"] == "user" || m["role"] == "assistant");
    let mut chat: Vec<Said> = both.map(|m| Said { peeso: m["role"] == "assistant", text: text(&m["content"]).unwrap_or_default() }).collect();
    let line = chat.pop().map(|m| m.text).filter(|_| text(&messages[messages.len() - 1]["content"]).is_some()).ok_or(Bad(400, "peeso reads text only"))?;
    if line.is_empty() {
        return Err(Bad(400, "the message is empty"));
    }
    Ok(Request { asked: Asked { chat, line }, stream: v["stream"] == true, usage: v["stream_options"]["include_usage"] == true })
}

/// What a request for a title gets.
pub const TITLE: &str = "Chat with peeso";

/// Whether a chat app, not a person, wrote this: it wants a title, a summary or tags for a
/// conversation it pastes in. Such a request is no part of any conversation.
pub fn is_chore(line: &str) -> bool {
    // The instruction comes first; what people wrote to each other after it doesn't count.
    let start: String = line.chars().take(400).collect::<String>().to_lowercase();
    let any = |words: &[&str]| words.iter().any(|w| start.contains(w));
    any(&["title", "summar", "tags", "follow-up", "search quer"])
        && any(&["conversation", "chat history", "chat_history"])
        && any(&["concise", "words or less", "word-or-less", "only return", "return only", "respond only", "only respond", "only output", "output only", "json", "### task", "analyze this conversation"])
}

/// What every part of one reply shares.
pub struct Reply {
    pub id: String,
    /// Seconds since 1970.
    pub created: u64,
    asked_words: usize,
}

fn words(s: &str) -> usize {
    s.split_whitespace().count()
}

impl Reply {
    pub fn new(id: String, created: u64, asked: &Asked) -> Self {
        Self { id, created, asked_words: asked.chat.iter().filter(|m| !m.peeso).map(|m| words(&m.text)).sum::<usize>() + words(&asked.line) }
    }

    fn usage(&self, text: &str) -> Value {
        let n = words(text);
        json!({"prompt_tokens": self.asked_words, "completion_tokens": n, "total_tokens": self.asked_words + n})
    }

    pub fn whole(&self, a: &Answer) -> String {
        let choice = json!({"index": 0, "message": {"role": "assistant", "content": a.text, "refusal": null}, "logprobs": null, "finish_reason": "stop"});
        let mut v = json!({"id": self.id, "object": "chat.completion", "created": self.created, "model": MODEL, "choices": [choice], "usage": self.usage(&a.text)});
        with_sources(&mut v, a);
        v.to_string()
    }

    fn chunk(&self, choices: Value) -> Value {
        json!({"id": self.id, "object": "chat.completion.chunk", "created": self.created, "model": MODEL, "choices": choices})
    }

    pub fn first(&self) -> String {
        self.chunk(json!([{"index": 0, "delta": {"role": "assistant", "content": ""}, "logprobs": null, "finish_reason": null}])).to_string()
    }

    pub fn part(&self, text: &str) -> String {
        self.chunk(json!([{"index": 0, "delta": {"content": text}, "logprobs": null, "finish_reason": null}])).to_string()
    }

    pub fn last(&self, a: &Answer) -> String {
        let mut v = self.chunk(json!([{"index": 0, "delta": {}, "logprobs": null, "finish_reason": "stop"}]));
        with_sources(&mut v, a);
        v.to_string()
    }

    pub fn count(&self, text: &str) -> String {
        let mut v = self.chunk(json!([]));
        v["usage"] = self.usage(text);
        v.to_string()
    }
}

fn with_sources(v: &mut Value, a: &Answer) {
    if !a.sources.is_empty() {
        v["sources"] = json!(a.sources);
    }
}

fn model(created: u64) -> Value {
    json!({"id": MODEL, "object": "model", "created": created, "owned_by": "peesoML"})
}

pub fn models(created: u64) -> String {
    json!({"object": "list", "data": [model(created)]}).to_string()
}

pub fn one_model(created: u64) -> String {
    model(created).to_string()
}

pub fn error(b: &Bad) -> String {
    let kind = if b.0 >= 500 { "server_error" } else { "invalid_request_error" };
    let code = match b.0 {
        401 => json!("invalid_api_key"),
        404 => json!("not_found"),
        _ => Value::Null,
    };
    json!({"error": {"message": b.1, "type": kind, "param": null, "code": code}}).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asked(v: Value) -> Result<Request, Bad> {
        read(v.to_string().as_bytes())
    }

    #[test]
    fn reads_the_users_messages() {
        let r = asked(json!({"model": "peeso", "stream": true, "temperature": 1, "messages": [
            {"role": "system", "content": "be nice"}, {"role": "user", "content": "what is\n a dog?"},
            {"role": "assistant", "content": "An animal."}, {"role": "user", "content": [{"type": "text", "text": "where\tis it?"}]}]})).unwrap();
        assert_eq!(r.asked, Asked { chat: vec![Said { peeso: false, text: "what is a dog?".into() }, Said { peeso: true, text: "An animal.".into() }], line: "where is it?".into() });
        assert!(r.stream && !r.usage);
    }

    #[test]
    fn says_what_is_wrong() {
        let user = |c: Value| json!([{"role": "user", "content": c}]);
        let status = |v| asked(v).unwrap_err().0;
        assert_eq!(status(json!({"model": "other", "messages": user(json!("hi"))})), 404);
        assert_eq!(status(json!({"messages": user(json!([{"type": "image_url", "image_url": {"url": "x"}}]))})), 400);
        assert_eq!(status(json!({"messages": user(json!("  "))})), 400);
        assert_eq!(status(json!({"messages": []})), 400);
        assert_eq!(status(json!({"messages": [{"role": "assistant", "content": "x"}]})), 400);
        assert_eq!(status(json!({"n": 2, "messages": user(json!("hi"))})), 400);
        assert_eq!(read(b"{").unwrap_err().0, 400);
    }

    #[test]
    fn a_title_request_is_not_a_message() {
        for chore in [
            "Provide a concise, 5-word-or-less title for the conversation, using title case conventions. Only return the title itself. Conversation: User: hi AI: Hi!",
            "Analyze this conversation and provide: 1. The detected language of the conversation 2. A concise title in the detected language",
            "### Task: Generate a concise, 3-5 word title with an emoji summarizing the chat history.",
            "Create a concise summary of the conversation so far. Return only the summary.",
        ] {
            assert!(is_chore(chore), "{chore}");
        }
        for person in ["what is a title?", "summarize the news", "what is a conversation?", "who holds the title of world champion?", "what is JSON used for?", "I had a bad conversation with my boss about my job title"] {
            assert!(!is_chore(person), "{person}");
        }
    }

    #[test]
    fn sources_are_there_only_when_there_are_some() {
        let r = Reply::new("x".into(), 1, &Asked { line: "one two".into(), ..Asked::default() });
        let v: Value = serde_json::from_str(&r.whole(&Answer { text: "a b c".into(), sources: vec!["WordNet".into()], more: false })).unwrap();
        assert_eq!((&v["sources"][0], &v["usage"]["total_tokens"]), (&json!("WordNet"), &json!(5)));
        assert!(!r.whole(&Answer::default()).contains("sources"));
    }
}
