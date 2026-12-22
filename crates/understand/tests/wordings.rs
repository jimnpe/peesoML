//! Wordings, small talk and follow-ups, one or two per rule. The seeded test over the real
//! knowledge is scripts/understand_test.py.

use understand::question::{Kind, Question, read};
use understand::talk::{self, Act, yes_no};
use understand::{History, Resolved};

fn plain(line: &str) -> Option<String> {
    read(line).map(|q| q.plain())
}

#[test]
fn rephrased_questions_become_the_plain_one() {
    for (line, want) in [
        ("Can you tell me what a kettle is?", "what is kettle?"),
        ("wondering what kettles are", "what is kettles?"),
        ("so what is a kettle exactly?", "what is kettle?"),
        ("tell me about kettles", "what is kettles?"),
        ("what can you use a kettle for?", "what is kettle used for?"),
        ("what's the point of a kettle?", "what is kettle used for?"),
        ("where can you find a kettle?", "where is kettle?"),
        ("any idea where the kettle is?", "where is kettle?"),
        ("what are the effects of rain?", "what does rain cause?"),
        ("how does rust happen?", "what causes rust?"),
        ("can you give me an antonym for tall?", "what is the opposite of tall?"),
        ("tall is the opposite of what?", "what is the opposite of tall?"),
        ("rust is red, isn't it?", "is rust red?"),
        ("would you say rust is red?", "is rust red?"),
        ("is rust usually red?", "is rust red?"),
        ("how is a kettle similar to a pan?", "what do kettle and pan have in common?"),
        ("what would stop working without electricity?", "what happens if electricity stops working?"),
    ] {
        assert_eq!(plain(line).as_deref(), Some(want), "{line}");
    }
}

#[test]
fn other_lines_are_left_alone() {
    for line in ["who won the game?", "tell me about my day", "what time is it?", "how do I get there from here?", "kettle", "the kettle is on", "can you tell me"] {
        assert_eq!(plain(line), None, "{line}");
    }
}

#[test]
fn small_talk() {
    for (line, act) in [
        ("Hey there!", Act::Greeting), ("good evening everybody", Act::Greeting), ("thank you so much", Act::Thanks), ("ok thanks, bye", Act::Thanks),
        ("uh okay see you later", Act::Bye), ("How are you?", Act::HowAreYou), ("hi, how's it going?", Act::HowAreYou), ("what's your name?", Act::WhoAreYou),
        ("I've got an idea", Act::Opening), ("I've got something to tell you", Act::Opening), ("can I tell you something?", Act::Opening),
        ("I am so happy", Act::GoodMood), ("not good", Act::BadMood), ("my day was horrible", Act::BadMood),
    ] {
        assert_eq!(talk::read(line), Some(act), "{line}");
    }
    for line in ["thanks to rain, what floods?", "what is good?", "is it bad?", "hello world program", "what are you made of?", "what is a robot?", "my dog is sad"] {
        assert_eq!(talk::read(line), None, "{line}");
    }
}

#[test]
fn yes_and_no() {
    for y in ["yes", "Yes please", "sure, go ahead", "ok", "please do", "do it", "yes, look it up", "of course"] {
        assert_eq!(yes_no(y), Some(true), "{y}");
    }
    for n in ["no", "no thanks", "nope", "don't", "not now", "no, that's ok"] {
        assert_eq!(yes_no(n), Some(false), "{n}");
    }
    for o in ["what is it?", "yes it rained all day", "no idea what you mean", "it is"] {
        assert_eq!(yes_no(o), None, "{o}");
    }
}

fn after(q: Question, line: &str) -> Option<String> {
    let mut h = History::default();
    h.push(q);
    match h.resolve(line)? {
        Resolved::Full(q) => Some(q.plain()),
        Resolved::Unclear(w) => Some(format!("? {w}")),
    }
}

#[test]
fn follow_ups_lean_on_the_last_question() {
    let kettle = || Question::new(Kind::What, "kettle", "");
    for (line, want) in [
        ("what is it used for?", "what is kettle used for?"), ("and where?", "where is kettle?"), ("where are they?", "where is kettle?"),
        ("what about pans?", "what is pans?"), ("and a pan?", "what is pan?"), ("what's the opposite of that?", "what is the opposite of kettle?"),
        ("is it hot?", "is kettle hot?"), ("how is it like a pan?", "what do kettle and pan have in common?"), ("what about that?", "? that"),
    ] {
        assert_eq!(after(kettle(), line).as_deref(), Some(want), "{line}");
    }
    assert_eq!(after(Question::new(Kind::Property, "ice", "cold"), "why is that?").as_deref(), Some("why ice cold?"));
    for line in ["why?", "what is a pan?", "is that true?", "what is IT support?", "and what is a pan?", "who made it?"] {
        assert_eq!(after(kettle(), line), None, "{line}");
    }
    assert_eq!(History::default().resolve("what is it?"), Some(Resolved::Unclear("it".into())));
    assert_eq!(History::default().resolve("what about pans?"), None);
}

#[test]
fn only_the_last_five_questions_are_kept() {
    let mut h = History::default();
    for i in 0..9 {
        h.push(Question::new(Kind::What, &format!("thing{i}"), ""));
    }
    assert_eq!(h.last().map(|q| q.x.as_str()), Some("thing8"));
    assert!(format!("{h:?}").matches("thing").count() == 5);
}
