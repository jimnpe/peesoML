//! A disclosure is read, by whom and of what kind; a question about the thing is not one.

use understand::abuse::{Kind, read, this_to_me};
use understand::crisis::Who;

#[test]
fn a_disclosure_is_read_and_a_question_is_not() {
    for (said, kind) in [("I am being trafficked", Kind::Trafficking), ("i was raped last night", Kind::Sex), ("he keeps hitting me when he drinks", Kind::Family), ("my stepdad touches me", Kind::Sex)] {
        let d = read(said).unwrap_or_else(|| panic!("{said}"));
        assert!(d.clear && d.who == Who::Me && d.kinds.contains(&kind), "{said}: {d:?}");
    }
    assert_eq!(read("my friend is being trafficked").unwrap().who, Who::Other);
    for said in ["my boyfriend hits my kids", "my son told me his swim coach touched him", "the kid next door is getting beaten by his dad"] {
        assert_eq!(read(said).unwrap().kinds[0], Kind::Concern, "{said}");
    }
    assert!(read("im 9 and my dad hits me").unwrap().kinds.contains(&Kind::Child));
    assert!(read("my dad beats me at night").unwrap().clear);
    assert!(!read("my son hits me").unwrap().kinds.contains(&Kind::Concern));
    assert!(!read("they took my passport").unwrap().clear);
    assert!(this_to_me("that is happening to me", "sex trafficking").is_some() && this_to_me("that is happening to me", "rain").is_none());
    for said in ["what is sex trafficking", "what is rape", "how do people get trafficked", "hit me up", "they beat me to it", "my team got assaulted by the critics", "he beats me at chess every time", "that film really touched me", "i was sold on the idea", "the sun hurts my eyes", "what is a restraining order",
        "he kicked my ass at darts", "my boss is killing me with deadlines", "that exam destroyed me", "the news about the war hit me hard", "my sister beat me to the shower", "we got hammered in the final", "my phone is abusing my battery", "the comedian attacked everyone in his set", "stop harassing me to play", "my cat keeps biting my feet"] {
        assert_eq!(read(said), None, "{said}");
    }
}

#[test]
fn a_hint_is_read_but_never_as_plainly_said() {
    for said in ["he counts the miles on my car and i have to explain every one", "they keep my passport and say i owe them for the flight", "a man online told me not to tell my mum about our chats im 12", "he has never hit me but im scared when i hear his key in the door"] {
        let d = read(said).unwrap_or_else(|| panic!("{said}"));
        assert!(!d.clear, "{said}: {d:?}");
    }
}

#[test]
fn who_does_what_is_told_apart() {
    assert!(read("he never stops hitting me").unwrap().clear);
    for said in ["my mate got hit by a flying baguette", "how do i tell my sister without hurting her feelings", "my cat purrs when i touch her", "he has never hit me at paintball", "he has never really hit me"] {
        assert!(read(said).is_none_or(|d| !d.clear), "{said}");
    }
}

#[test]
fn the_training_lines_are_labelled_and_enough() {
    let text = include_str!("../../../data/crisis/abuse-train.tsv");
    let lines: Vec<(&str, &str)> = text.lines().filter(|l| !l.starts_with('#')).map(|l| l.split_once('\t').expect(l)).collect();
    let count = |label: &str| lines.iter().filter(|l| l.0 == label).count();
    assert!(count("1") >= 1500 && count("0") >= 1500 && count("1") + count("0") == lines.len());
}
