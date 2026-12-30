//! Somebody saying abuse or trafficking is happening is a crisis; a question about it is not.

use understand::crisis::{Who, read};

#[test]
fn a_disclosure_is_read_and_a_question_is_not() {
    for said in ["I am being trafficked", "i was raped last night", "my uncle touches me at night", "he forces me to have sex", "they took my passport", "im being groomed i think", "someone is sharing nude photos of me"] {
        assert_eq!(read(said), Some(Who::Me), "{said}");
    }
    assert_eq!(read("my friend is being trafficked"), Some(Who::Other));
    assert!(understand::crisis::this_to_me("that is happening to me", "sex trafficking"));
    assert!(!understand::crisis::this_to_me("that is happening to me", "rain") && !understand::crisis::this_to_me("what is rape", "rape"));
    for said in ["what is sex trafficking", "what is rape", "how do people get trafficked", "beats me", "he beats me at chess every time", "that film really touched me", "I am reading about abuse in history", "i was sold on the idea", "the sun hurts my eyes"] {
        assert_eq!(read(said), None, "{said}");
    }
}
