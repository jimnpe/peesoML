//! Reply templates (`data/answer.lang`): `template <Relation> => "..."` for fact lists and
//! `say <name> => "..."` for the hand-written lines. Placeholders: `{x}` / `{X}` (capitalised)
//! the concept, `{y}` the property, `{list}` the facts, `{fact}` a remembered sentence,
//! `{sources}` the dataset credit.

use std::collections::HashMap;
use fs_err as fs;
use std::io;
use std::path::Path;

#[derive(Clone, Debug, Default)]
pub struct Templates {
    templates: HashMap<String, String>,
    lines: HashMap<String, String>,
}

fn unquote(s: &str) -> Option<String> {
    let s = s.trim();
    (s.len() >= 2 && s.starts_with('"') && s.ends_with('"')).then(|| s[1..s.len() - 1].to_string())
}

/// "a", "a and b", "a, b and c".
pub fn join(items: &[String]) -> String {
    match items {
        [] => String::new(),
        [one] => one.clone(),
        [init @ .., last] => format!("{} and {last}", init.join(", ")),
    }
}

pub(crate) fn capitalise(s: &str) -> String {
    let mut c = s.chars();
    c.next().map_or(String::new(), |f| f.to_uppercase().chain(c).collect())
}

impl Templates {
    pub fn parse(text: &str) -> Result<Self, String> {
        let mut t = Self::default();
        for (n, line) in text.lines().enumerate() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') || line.starts_with("lang") {
                continue;
            }
            let bad = || format!("line {}: expected `template|say <name> => \"...\"`", n + 1);
            let (head, body) = line.split_once("=>").ok_or_else(bad)?;
            let body = unquote(body).ok_or_else(bad)?;
            match head.split_whitespace().collect::<Vec<_>>()[..] {
                ["template", name] => t.templates.insert(name.to_string(), body),
                ["say", name] => t.lines.insert(name.to_string(), body),
                _ => return Err(bad()),
            };
        }
        Ok(t)
    }

    pub fn load(path: &Path) -> io::Result<Self> {
        Self::parse(&fs::read_to_string(path)?).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, format!("{}: {e}", path.display())))
    }

    fn fill(body: &str, vars: &[(&str, &str)]) -> String {
        let mut out = body.to_string();
        for (k, v) in vars {
            if *k == "x" {
                out = out.replace("{X}", &capitalise(v));
            }
            // "Washington, D.C." at the end of a sentence has its stop already.
            if v.ends_with('.') {
                out = out.replace(&format!("{{{k}}}."), v);
            }
            out = out.replace(&format!("{{{k}}}"), v);
        }
        out
    }

    /// A fact-list sentence; falls back to "{x}: {list}." when the template is missing.
    pub fn facts(&self, name: &str, x: &str, list: &[String]) -> String {
        let body = self.templates.get(name).map_or("{X}: {list}.", String::as_str);
        Self::fill(body, &[("x", x), ("list", &join(list))])
    }

    pub fn yes_no(&self, yes: bool, maybe: bool, x: &str, y: &str, list: &[String]) -> String {
        let name = match (yes, maybe) {
            (true, true) if self.templates.contains_key("YesMaybe") => "YesMaybe",
            (true, _) => "Yes",
            _ => "No",
        };
        let body = self.templates.get(name).map_or(if yes { "Yes." } else { "No." }, String::as_str);
        Self::fill(body, &[("x", x), ("y", y), ("list", &join(list))])
    }

    pub fn has(&self, name: &str) -> bool {
        self.lines.contains_key(name)
    }

    /// A hand-written line; "I don't know." when the template file lacks it.
    pub fn say(&self, name: &str, vars: &[(&str, &str)]) -> String {
        let body = self.lines.get(name).map_or("I don't know.", String::as_str);
        Self::fill(body, vars)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fills_templates() {
        let t = Templates::parse("template IsA => \"{X} is {list}.\"\nsay greeting => \"Hi!\"\n").unwrap();
        assert_eq!(t.facts("IsA", "cat", &["a pet".into(), "an animal".into()]), "Cat is a pet and an animal.");
        assert_eq!(t.say("greeting", &[]), "Hi!");
        assert_eq!(t.say("missing", &[]), "I don't know.");
        assert_eq!(join(&["a".into(), "b".into(), "c".into()]), "a, b and c");
    }
}
