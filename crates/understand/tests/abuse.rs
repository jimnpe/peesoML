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
