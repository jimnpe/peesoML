//! "What boats does X build?" is about X, in small letters too: X is what gets looked up, "they"
//! finds it past the kind asked for, and a name one letter from a question word stays a name.
//! Every name here is made up.

#[path = "support/api.rs"]
#[allow(dead_code)]
mod support;

use std::fs;

use almanac::Prop;
use support::{Home, Talk};

/// (name, what it is): "quicj" is one letter from "quick", "wich" from "which".
const NAMES: [(&str, &str); 3] = [("Quicj", "car brand"), ("Wich", "business"), ("Ada Blick", "designer")];

/// A chat: each line, and what its reply must have.
type Chat = &'static [(&'static str, &'static str)];

const CHATS: [Chat; 6] = [
    &[("what's a quicj?", "car brand"), ("what cars do they make?", "look up Quicj?"), ("no", ""), ("what cars does quicj make?", "look up Quicj?")],
    &[("which boats does wich build?", "look up Wich?")],
    &[("what lamps did ada blick design?", "look up Ada Blick?")],
    &[("and which kind of kayak does zorvat sell?", "look up Zorvat?")],
    &[("what is a wich?", "business"), ("how many boats have they built?", "look up Wich?")],
    // Two things fit "they": which one.
    &[("do quicj and wich have anything in common?", ""), ("which boats do they sell?", " or ")],
];

#[test]
fn the_kind_is_never_looked_up() {
    for (n, chat) in CHATS.iter().enumerate() {
        let (h, keys) = Home::new(&format!("kind{n}"), &["ann"]);
        let dir = h.dir.join("users/ann");
        fs::create_dir_all(&dir).unwrap();
        for (i, (name, kind)) in NAMES.iter().enumerate() {
            let url = format!("https://en.wikipedia.org/wiki/Name_{i}");
            let item = online::notes::item(&url, 50, name, kind, &[(Prop::Founded, "1900".to_string(), url.clone())], "2026-12-28");
            online::notes::keep(&dir.join("online.hdc"), &item, &[]).unwrap();
        }
        let server = h.serve_with(&["--search"]);
        let mut talk = Talk::default();
        for (line, want) in *chat {
            let said = talk.text(&server, &keys[0], line);
            assert!(said.contains(want), "{line}: {said}");
        }
    }
}
