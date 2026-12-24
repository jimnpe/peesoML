//! Short reactions: "ok", "sounds good", "not sure", "no, that's all", "haha". A line counts
//! only when every word of it belongs to such talk and at least one word carries it, so "that
//! would be perfect" is one and "a perfect number" isn't. A question is never one.

use crate::shape::{fit, strip_end, strip_start};
use crate::talk::Act;

const YES: [&str; 37] = [
         "yes", "yeah", "yep", "yup", "yea", "yeap", "ya", "ok", "okay", "okey", "okie", "k", "kk", "sure", "alright", "alrighty", "right", "correct", "true", "exactly", "precisely", "indeed", "absolutely", "definitely", "certainly", "totally", "agreed",
    "affirmative", "positive", "confirmed", "deal", "roger", "understood", "noted", "gotcha", "mhm", "accurate",
];
const NICE: [&str; 34] = [
    "good", "great", "perfect", "fine", "nice", "cool", "awesome", "amazing", "excellent", "wonderful", "lovely", "fantastic", "terrific", "brilliant", "super", "superb", "sweet", "neat", "interesting", "fun", "wow", "fair", "splendid", "impressive", "helpful",
    "fascinating", "yummy", "tasty", "delicious", "doable", "acceptable", "reasonable", "ideal", "better",
];
/// Said of what was answered.
const WRONG: [&str; 7] = ["wrong", "incorrect", "false", "untrue", "inaccurate", "mistaken", "erroneous"];
const NO: [&str; 8] = ["no", "nope", "nah", "naw", "nay", "negative", "never", "nothing"];
/// "I am not sure": none of these alone, except the first six.
const UNSURE: [&str; 21] = ["maybe", "perhaps", "possibly", "dunno", "idk", "unsure", "uncertain", "undecided", "either", "possible", "possibility", "sure", "certain", "know", "tell", "say", "decide", "remember", "answer", "confident", "clue"];
const UNSURE_ALONE: usize = 11;
/// What leaves the subject: "that is all I need".
const DONE: [&str; 9] = ["all", "it", "everything", "nothing", "else", "set", "need", "needed", "done"];
const LAUGH: [&str; 12] = ["haha", "hahaha", "hahahaha", "ha", "hah", "hehe", "heh", "lol", "lmao", "rofl", "hihi", "funny"];
/// Words of anyone's reaction that carry nothing on their own.
const AROUND: [&str; 76] = [
    "that", "this", "it", "is", "was", "would", "will", "should", "be", "am", "are", "sounds", "sound", "seems", "looks", "works", "work", "very", "really", "so", "pretty", "quite", "too", "just", "much", "well", "oh", "ah", "aha", "um", "uh", "huh", "er", "hm", "hmm", "mm",
    "a", "an", "the", "for", "me", "now", "then", "today", "with", "to", "i", "you", "we", "think", "guess", "suppose", "believe", "one", "please", "sir", "man", "dude", "buddy", "actually", "honestly", "enough", "again", "and", "but", "at", "of", "course", "sorry", "even", "in", "still", "way", "as", "by", "real",
];
const AROUND_UNSURE: [&str; 25] = ["them", "other", "how", "respond", "my", "not", "do", "can", "really", "yet", "about", "either", "or", "yes", "no", "both", "could", "might", "may", "have", "right", "there", "say", "maybe", "true"];
const AROUND_NO: [&str; 16] = ["not", "do", "need", "want", "any", "more", "ok", "okay", "good", "fine", "right", "true", "had", "right", "else", "anything"];
const AROUND_DONE: [&str; 20] = ["not", "do", "have", "got", "had", "no", "nope", "nah", "yes", "yeah", "ok", "okay", "good", "great", "alright", "right", "anything", "more", "wanted", "should"];

const ACK_SHAPES: &[&str] = &[
    "[that|it|this] should|would|will|could|might|seems|appears [to] work|do [just] [fine|great|perfectly] [for] [me|us]", "[that|it|this] sounds|sound|looks|seems [about] right [to] [me]", "[please] proceed|continue", "[please] go on", "[that|it|this] is|was a [very|really] good|great|nice|perfect|fine|lovely choice|option|idea|one|plan|pick", "that|this|the one will|would|should|can work|do", "i approve", "you [have] got everything|it|that [all] right|correct", "i am interested", "[that|it|this] sounds|sound|looks|seems like [just|exactly] what|the [one] i want|wanted|need|needed|like", "[that|it|this] sounds|sound|looks|seems like [just|exactly] what i am|was looking|hoping for", "you got it|that right|correct", "i am down with|for that|it", "that is what i said|meant|want|wanted|need|needed",
    "that|this|the trip|one|flight|hotel|movie|place|time|event|room|car sounds|looks|seems|is|works good|great|perfect|fine|nice|lovely|ok|okay [for|to] [me]",
    "[that|it] [one] works|suits [for] [me] [fine|well]",
    "i|it|that|they do|does|will|did|can|am", "please", "[that|this|it] [is] [exactly|just|precisely] what i want|wanted|need|needed|meant", "[that|it] [is] not [too|so|that|half] bad", "i can|will do that|it|this",
    "[i] think|believe|hope|guess so [too]", "it [sure|really] is", "okie|okey dokie|doke|dokey",
    "i see [now]", "[i] [have] got|get it|that|you [now]", "you got|bet it|that", "[that|it] makes [perfect|total] sense [now]", "good to know", "will do", "go for|ahead it", "go ahead", "why not", "do that|it|so [please]", "lets|let us|me do|go with|that|it|this|for|one [that|it|one|this|one]",
    "by all means", "like|as you like|want|wish", "[i] agree", "[i] like it|that|this|the [one|idea|sound|sounds] [of] [that|it]", "[that|it|this] sounds|sound|seems|looks like a [good|great|nice|fine|real] plan|idea|deal|option|choice|winner [to] [me]",
];
const UNSURE_SHAPES: [&str; 17] = [
    "[i] have|had|really no [real|earthly] idea|clue|preference|opinion [at] [all]", "no idea|clue|preference|opinion", "not a clue", "[i] do|have not [have] a|any [strong] clue|idea|preference|opinion", "who knows", "[that|it] depends", "hard|difficult|tough to say|tell|decide", "beats me", "[i] guess|suppose [not|maybe]",
    "[it|that] does not [really] matter [to] [me]", "[i] do not [really] mind|care", "i am [still] thinking [about] [it]", "let me think [about] [it|that]", "[i] [will] have|need to think [about] [it|that]", "either|both|any [one] [of] [them] [is|would|will] [work|works|fine|good|ok|okay]", "whatever", "[i] can not [really] make up my mind",
];
const NO_SHAPES: &[&str] = &[
    "not just|right now|yet", "not at this|the time|moment", "[no] [that|it|this] is not required|necessary|needed", "i do not mind [any]", "[i] do not want|need [to|it|that|them|any|one]", "[i] have decided not to","[not] [right] [now] maybe|perhaps|some another|other|next time|day", "maybe later|tomorrow", "not|nothing [at] [the] [moment|present] [in] [particular]", "i think not", "[no] that is not what i want|wanted|asked|meant","not [right] now|today|yet|really|interested|necessary|needed", "not at all", "not that|this one", "[please] do not [do] [that|it]", "i [would] rather not", "never mind", "forget it", "no need"];
const DONE_SHAPES: &[&str] = &["[that|this] is all i want|wanted", "[for|right] now we are good|fine|done", "we are good|fine|done [for] [now]","i am [all] good|done|finished|set [now|here|thanks]", "[that|it] will do [it]"];
/// Longer lines say something of their own.
const MOST: usize = 10;

pub(crate) fn everyday() -> impl Iterator<Item = &'static str> {
    let shapes = ACK_SHAPES.iter().chain(&UNSURE_SHAPES).chain(NO_SHAPES).chain(DONE_SHAPES).flat_map(|s| s.split([' ', '|', '[', ']']));
    shapes.chain([&YES[..], &NICE, &NO, &WRONG, &UNSURE, &DONE, &LAUGH, &AROUND].into_iter().flatten().copied())
}

fn any(w: &[String], list: &[&str]) -> bool {
    w.iter().any(|x| list.contains(&x.as_str()))
}

fn only(w: &[String], lists: &[&[&str]]) -> bool {
    w.iter().all(|x| lists.iter().any(|l| l.contains(&x.as_str())))
}

/// "Is it good", "are you sure": asked, even with no question mark.
fn asks(w: &[String]) -> bool {
    let two = |n: usize| w.get(n).map_or("", String::as_str);
    let verb = ["is", "are", "was", "were", "am", "will", "would", "should", "can", "could", "do", "does", "did", "may", "might", "have", "has"].contains(&two(0));
    verb && ["i", "you", "it", "that", "this", "we", "they", "he", "she", "there", "the", "a", "an"].contains(&two(1)) && !(two(0) == "do" && ["that", "it", "this"].contains(&two(1)))
}

/// The reaction that `w`, the words of `line`, is.
pub(crate) fn read(line: &str, w: &[String]) -> Option<Act> {
    if w.is_empty() || w.len() > MOST || line.contains('?') || asks(w) {
        return None;
    }
    // "Oh sorry, no idea", "yes, sure, I see": the words around a fixed saying.
    let end = ["then", "please", "now", "for now", "too", "sorry", "honestly", "actually", "at all", "today", "ok", "okay"];
    let (mut bare, mut barer) = (w.to_vec(), w.to_vec());
    strip_start(&mut bare, &["please", "oh", "ah", "um", "uh", "hm", "hmm", "well", "sorry", "honestly", "actually", "and", "so", "but", "then", "just"]);
    strip_start(&mut barer, &["please", "oh", "ah", "um", "uh", "well", "yes", "yeah", "yep", "ok", "okay", "sure", "alright", "right", "cool", "great", "sorry", "so", "then", "no", "nope", "nah"]);
    strip_end(&mut bare, &end);
    strip_end(&mut barer, &end);
    let shapes = |list: &[&str]| list.iter().any(|s| [w, &bare, &barer].iter().any(|w| fit(s, w).is_some()));
    let not = any(w, &["not"]);
    let no = any(w, &NO);

    if any(w, &LAUGH) && only(w, &[&AROUND, &LAUGH, &YES, &NICE]) {
        return Some(Act::Laugh);
    }
    let unsure = w.iter().any(|x| UNSURE[..UNSURE_ALONE].contains(&x.as_str())) || (not && any(w, &UNSURE));
    if shapes(&UNSURE_SHAPES) || (unsure && only(w, &[&AROUND, &AROUND_UNSURE, &UNSURE])) {
        return Some(Act::Unsure);
    }
    // "That's it", "no, nothing else", "I'm all set", but not "it is" or "not all".
    let finished = w.windows(2).any(|p| matches!((p[0].as_str(), p[1].as_str()), ("is" | "be" | "was" | "am", "all" | "it" | "everything") | ("all", "set" | "i" | "good" | "done") | ("everything", "i" | "for") | ("nothing" | "anything", "else" | "more")));
    if shapes(DONE_SHAPES) || (finished && !(not && !any(w, &["need", "else", "more"])) && only(w, &[&AROUND, &AROUND_DONE, &DONE])) {
        return Some(Act::Done);
    }
    if any(w, &WRONG) && only(w, &[&AROUND, &WRONG, &NO, &["not", "completely", "totally", "definitely", "statement", "information", "answer", "right", "true", "turns", "out"]]) {
        return Some(Act::Disagree);
    }
    if shapes(NO_SHAPES) || (no && only(w, &[&AROUND, &AROUND_NO, &NO])) || (not && (any(w, &YES) || any(w, &NICE) || any(w, &["so"])) && only(w, &[&AROUND, &AROUND_NO, &YES, &NICE])) {
        return Some(Act::No);
    }
    if shapes(ACK_SHAPES) || (!not && (any(w, &YES) || any(w, &NICE) || w == ["of", "course"] ||  w == ["uh", "huh"]) && only(w, &[&AROUND, &YES, &NICE, &["all", "do", "fact", "truth", "thing", "answer", "case", "plan", "idea", "did", "me"]])) {
        return Some(Act::Ack);
    }
    // Nothing but "hmm".
    only(w, &[&["hm", "hmm", "mm", "um", "uh", "er", "well"]]).then_some(Act::Unsure)
}
