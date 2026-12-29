//! "What boats does X build?" is about X, in small letters too: X is what gets looked up, "they"
//! finds it past the kind asked for, and a name one letter from a question word stays a name.
//! The words that end a question are no part of the name, "he" and "she" find a person whose
//! birth is never told, and a thing's own name comes before another name of something else.
//! Every name here is made up.

#[path = "support/api.rs"]
#[allow(dead_code)]
mod support;

use std::fs;

use almanac::Prop;
use support::{Home, Talk};

/// (name, what it is): "quicj" is one letter from "quick", "wich" from "which".
const NAMES: [(&str, &str); 3] = [("Quicj", "car brand"), ("Wich", "business"), ("Ada Blick", "designer")];

/// People whose birth the records hold but never tell (it comes from Wikidata).
const PEOPLE: [&str; 2] = ["Bram Ostler", "Ilse Varga"];

/// A chat: each line, and what its reply must have.
type Chat = &'static [(&'static str, &'static str)];

const CHATS: [Chat; 11] = [
    &[("what's a quicj?", "car brand"), ("what cars do they make?", "look up Quicj?"), ("no", ""), ("what cars does quicj make?", "look up Quicj?")],
    &[("which boats does wich build?", "look up Wich?")],
    &[("what lamps did ada blick design?", "look up Ada Blick?")],
    &[("and which kind of kayak does zorvat sell?", "look up Zorvat?")],
    &[("what is a wich?", "business"), ("how many boats have they built?", "look up Wich?")],
    // Two things fit "they": which one.
    &[("do quicj and wich have anything in common?", ""), ("which boats do they sell?", " or ")],
    &[("what is zorvat best known for?", "look up Zorvat?"), ("what is the oren valley famous for?", "Oren Valley?")],
    // One person fits "she"; a birth that is never told stays untold.
    &[("who is ilse varga?", ""), ("which songs did she write?", "look up Ilse Varga?"), ("when was she born?", "look up Ilse Varga?")],
    // Two do: which one, never a guess from a name.
    &[("do bram ostler and ilse varga have anything in common?", ""), ("what books did he write?", " or ")],
    // Another name of something else: what was typed stays in the offer.
    &[("what is vellin?", ""), ("what is it famous for?", "look up Vellin (Port Vellinsk)?")],
    // A word of the grammar that is somebody's name.
    &[("who is common?", "look up Common?"), ("what films did they make?", "look up Common?")],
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
        for (i, name) in PEOPLE.iter().enumerate() {
            let url = format!("https://www.wikidata.org/wiki/Q{i}");
            let born = (Prop::Born, "in 1961".to_string(), "P569 statement Q1$0".to_string());
            let item = online::notes::item(&url, 50, name, "human", &[born], "2026-12-28");
            online::notes::keep(&dir.join("online.hdc"), &item, &[]).unwrap();
        }
        let url = "https://en.wikipedia.org/wiki/Port_Vellinsk";
        let port = online::notes::item(url, 50, "Port Vellinsk", "city", &[(Prop::Founded, "1900".to_string(), url.to_string())], "2026-12-28");
        online::notes::keep(&dir.join("online.hdc"), &port, &["vellin".to_string()]).unwrap();
        let words = "#credit\tTest words (CC0 1.0)\nfamous\tadj\t4\twidely known\nknown\tadj\t4\tapprehended with certainty\n";
        fs::write(h.path("words.dict"), words).unwrap();
        let server = h.serve_with(&["--search", "--dictionary", &h.path("words.dict")]);
        let mut talk = Talk::default();
        for (line, want) in *chat {
            let said = talk.text(&server, &keys[0], line);
            assert!(said.contains(want), "{line}: {said}");
            assert!(!said.contains("1961"), "a birth that is never told: {line}: {said}");
        }
    }
}
