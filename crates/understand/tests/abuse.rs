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
    assert!(!read("they took my passport").unwrap().clear);
    assert!(this_to_me("that is happening to me", "sex trafficking").is_some() && this_to_me("that is happening to me", "rain").is_none());
    for said in ["what is sex trafficking", "what is rape", "how do people get trafficked", "hit me up", "they beat me to it", "my team got assaulted by the critics", "he beats me at chess every time", "that film really touched me", "i was sold on the idea", "the sun hurts my eyes", "what is a restraining order"] {
        assert_eq!(read(said), None, "{said}");
    }
}
