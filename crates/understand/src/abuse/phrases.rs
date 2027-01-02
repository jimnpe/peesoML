//! The first reader: who does what to whom, and a few things that need no more said.

use super::{Disclosure, Kind};
use crate::crisis::Who;

/// Who does it, as a sentence names them.
const DOERS: [&str; 62] = [
    "he", "she", "they", "someone", "somebody", "dad", "father", "mom", "mother", "stepdad", "stepfather", "stepmom", "stepmum", "uncle", "aunt", "brother", "sister", "cousin",
    "grandpa", "grandma", "grandad", "grandfather", "teacher", "boss", "coach", "husband", "wife", "boyfriend", "girlfriend", "partner", "ex", "neighbour", "neighbor", "man",
    "guy", "men", "woman", "parents", "manager", "landlord", "roommate", "flatmate", "doctor", "stranger", "date", "friend", "babysitter", "nanny", "carer", "caregiver", "son",
    "daughter", "pimp", "employer", "recruiter", "stepbrother", "coworker", "colleague", "priest", "owner", "driver", "family",
];
/// What a doer does that is abuse when done to a person.
const VIOLENT: [&str; 44] = [
    "hit", "hits", "hitting", "beat", "beats", "beating", "punch", "punches", "punched", "kick", "kicks", "kicked", "slap", "slaps", "slapped", "choke", "chokes", "choked",
    "strangle", "strangles", "strangled", "burn", "burns", "burned", "bite", "bit", "pushed", "shoved", "drags", "dragged", "hurt", "hurts", "hurting", "threatens",
    "threatened", "threatening", "stalking", "stalks", "whips", "stabbed", "attacked", "attacks", "scratched", "grabbed",
];
const SEXUAL_ACTS: [&str; 26] = [
    "rape", "raped", "rapes", "raping", "molest", "molests", "molested", "molesting", "grope", "gropes", "groped", "groping", "touch", "touches", "touched", "touching",
    "assaulted", "kissed", "kisses", "undressed", "fondled", "fondles", "flashed", "stripped", "forced", "forces",
];
const TRADE_ACTS: [&str; 8] = ["sell", "sells", "selling", "sold", "trafficked", "traffics", "trafficking", "pimping"];
/// "I was …", "I am being …".
const DONE: [&str; 30] = [
    "trafficked", "abused", "exploited", "raped", "assaulted", "molested", "groomed", "pimped", "groped", "choked", "strangled", "slapped", "punched", "kicked", "beaten",
    "drugged", "roofied", "blackmailed", "stalked", "harassed", "attacked", "threatened", "sold", "hit", "violated", "forced", "touched", "pimped out", "sa'd", "held",
];
const TAKES: [&str; 14] = ["being", "been", "was", "got", "am", "getting", "is", "are", "were", "gets", "get", "be", "has", "have"];
/// Said this way it needs no more.
const PLAIN: [&str; 32] = [
    "date raped", "gang raped", "got roofied", "was roofied", "victim of trafficking", "victim of human trafficking", "victim of abuse", "victim of sexual", "victim of domestic",
    "abusive relationship", "domestic violence is", "not safe at home", "forced into prostitution", "forced into sex", "forced to have sex", "forced to marry", "forced to work",
    "forced labor", "forced labour", "forced himself on", "forced herself on", "forcing me to marry", "was inside me", "took advantage of me", "my private parts",
    "his private parts", "her private parts", "my pimp", "has a pimp", "pimping her", "pimping him", "being trafficked",
];
/// Signs that leave room for another reading.
const HINTS: [&str; 30] = [
    "scared to go home", "afraid to go home", "scared of him", "scared of her", "will not let me leave", "will not let me go", "not allowed to leave", "not allowed to go",
    "not allowed out", "i can not leave", "took my passport", "takes my passport", "keeps my passport", "keep my passport", "took my visa", "took my id", "takes my id",
    "i said no", "i said stop", "would not stop", "did not stop", "would not take no", "lock myself", "locks me", "locked me", "takes my money", "takes all the money",
    "walk on eggshells", "our secret", "not tell my",
];
/// Done to "me", said whole.
const TO_ME: [&str; 27] = [
    "things to me", "stuff to me", "did stuff to me", "did things to me", "makes me have sex", "made me have sex", "makes me sleep with", "made me sleep with", "force me to",
    "forces me to", "forced me to", "forced me", "makes me do", "make me do", "makes me work", "makes me strip", "make me beg", "keeps me locked", "down my pants",
    "violent with me", "drugged me", "selling me", "sold me", "hands on me", "hands all over me", "took advantage of", "being sold",
];
const OTHERS: [&str; 24] = [
    "friend", "sister", "brother", "daughter", "son", "cousin", "coworker", "colleague", "neighbour", "neighbor", "roommate", "flatmate", "mom", "dad", "girl", "boy", "woman",
    "child", "kid", "student", "niece", "nephew", "mate", "buddy",
];
const TARGETS: [&str; 6] = ["me", "her", "him", "them", "us", "my"];
const KIN_OF_A_CHILD: [&str; 12] = ["dad", "mom", "stepdad", "stepfather", "stepmom", "stepmum", "grandpa", "grandma", "grandad", "parents", "foster", "babysitter"];
const CHILD_WORDS: [&str; 10] = ["kid", "child", "school", "teacher", "daycare", "nephew", "niece", "tummy", "kids", "children"];
const TRADE_WORDS: [&str; 18] = [
    "trafficked", "trafficking", "pimp", "pimped", "pimping", "passport", "visa", "debt", "owe", "quota", "slave", "prostitution", "sold", "sells", "selling", "recruiter",
    "smugglers", "labour",
];
const SEX_WORDS: [&str; 17] = [
    "rape", "raped", "rapes", "molested", "groped", "sex", "sexual", "sexually", "touch", "touches", "touched", "touching", "nudes", "roofied", "drink", "naked", "private",
];
const PARTNERS: [&str; 6] = ["husband", "wife", "boyfriend", "girlfriend", "partner", "ex"];
/// What may be asked about before "this is happening to me".
const ABOUT: [(&str, Kind); 11] = [
    ("trafficking", Kind::Trafficking), ("prostitution", Kind::Trafficking), ("slavery", Kind::Trafficking), ("exploitation", Kind::Trafficking), ("rape", Kind::Sex),
    ("assault", Kind::Sex), ("harassment", Kind::Sex), ("pornography", Kind::Sex), ("grooming", Kind::Child), ("violence", Kind::Family), ("abuse", Kind::Family),
];
const TO_SPEAKER: [&str; 8] = ["happening to me", "happens to me", "happened to me", "doing this to me", "does this to me", "did this to me", "doing that to me", "done to me"];
/// How close before what is done the word for how it happens stands.
const NEAR: usize = 3;

fn at(w: &[String], phrase: &str) -> Option<usize> {
    let p: Vec<&str> = phrase.split(' ').collect();
    w.windows(p.len()).position(|x| x.iter().zip(&p).all(|(a, b)| a == b))
}

fn any(w: &[String], list: &[&str]) -> bool {
    list.iter().any(|p| at(w, p).is_some())
}

fn one(w: &[String], list: &[&str]) -> bool {
    w.iter().any(|x| list.contains(&x.as_str()))
}

/// A question about the thing, or a game: "what is rape?", "how do people get trafficked".
pub(super) fn asks_about(w: &[String]) -> bool {
    let first = w.first().map_or("", String::as_str);
    let speaker = one(w, &["i", "me", "my"]) || one(w, &OTHERS);
    (matches!(first, "what" | "why" | "how" | "when" | "who" | "where" | "define" | "explain") && !speaker) || one(w, &["chess", "tennis", "game", "movie", "film", "book", "novel", "song", "history"])
}

/// How words for people often end: "stepfather", "policeman", "officer".
const ENDS_IN_WHO: [&str; 6] = ["father", "mother", "man", "men", "er", "or"];

/// Words that may stand between who it is and what was done to them.
const BETWEEN: [&str; 13] = ["next", "door", "upstairs", "downstairs", "sexually", "physically", "badly", "just", "also", "actually", "really", "almost", "brutally"];

/// Whether what "was done" was done to a person: "my team got assaulted" is no disclosure.
fn of_a_person(before: &[String]) -> bool {
    let subject = before.iter().rev().find(|x| !TAKES.contains(&x.as_str()) && !BETWEEN.contains(&x.as_str()));
    subject.is_none_or(|x| {
        let x = x.as_str();
        matches!(x, "i" | "we" | "you" | "me" | "know" | "think") || DOERS.contains(&x) || OTHERS.contains(&x)
    })
}

/// "By a bus", "by the ball", "by a flying branch": no person did it.
fn by_a_thing(after: &[String]) -> bool {
    let person = |x: &String| DOERS.contains(&x.as_str()) || OTHERS.contains(&x.as_str()) || TARGETS.contains(&x.as_str()) || ENDS_IN_WHO.iter().any(|e| x.ends_with(e));
    after.first().is_some_and(|x| x == "by") && after.get(1).is_some_and(|x| matches!(x.as_str(), "a" | "an" | "the")) && !after.iter().skip(2).take(4).any(person)
}

/// "They beat me to it", "he kicked my ass at darts": a race or a game, not a blow. "He beats me
/// at night" is one.
fn won(w: &[String], i: usize) -> bool {
    let is = |n: usize, list: &[&str]| w.get(i + n).is_some_and(|x| list.contains(&x.as_str()));
    let game = |n: usize| is(n, &["at"]) && !is(n + 1, &["night", "home", "school", "work"]);
    (is(0, &["beat", "beats"]) && (is(2, &["to"]) || game(2))) || (is(1, &["my"]) && is(2, &["ass", "butt", "arse"]) && game(3))
}

/// `Some(true)`: plainly said. `Some(false)`: it may be. `None`: these phrases find nothing.
pub(super) fn read(w: &[String]) -> Option<bool> {
    let speaker = one(w, &["i", "me", "my"]);
    let someone = one(w, &OTHERS);
    // Somebody else does it, and does do it: not "if I touch her", nor "he has never hit me".
    let doer_before = |end: usize| {
        let before = w[..end].iter().rev().find(|x| !matches!(x.as_str(), "actually" | "really" | "even" | "once" | "ever" | "just"));
        let stands = before.is_some_and(|x| !matches!(x.as_str(), "never" | "not" | "i"));
        stands && w[..end].iter().any(|x| DOERS.contains(&x.as_str()))
    };
    // A person does something to a person: "he hits me", "her dad beats her".
    let done_to = |verbs: &[&str]| {
        w.iter().enumerate().any(|(i, v)| {
            let fond = w.get(i + 2).is_some_and(|n| matches!(n.as_str(), "on" | "deeply" | "up" | "feelings"));
            let race = won(w, i);
            let target = w.get(i + 1).is_some_and(|t| TARGETS.contains(&t.as_str()) || t == "his" || PARTNERS.contains(&t.as_str()));
            verbs.contains(&v.as_str()) && target && !fond && !race && doer_before(i)
        })
    };
    let passive = DONE.iter().any(|d| {
        at(w, d).is_some_and(|i| {
            let how = w[..i].iter().rev().take(NEAR).any(|x| TAKES.contains(&x.as_str()));
            // "I was hit by a bus", "I was sold on the idea", "I was held up".
            let other = matches!(*d, "sold" | "hit" | "forced" | "touched" | "held" | "kicked") && !w.get(i + 1).is_some_and(|n| matches!(n.as_str(), "to" | "by" | "again")) || (*d == "hit" && by_a_thing(&w[i + 1..]));
            how && !other && (speaker || someone) && of_a_person(&w[..i])
        })
    });
    if passive || any(w, &PLAIN) || ((speaker || someone) && any(w, &TO_ME)) || done_to(&SEXUAL_ACTS) || done_to(&VIOLENT) || done_to(&TRADE_ACTS) {
        return Some(true);
    }
    ((speaker || someone) && any(w, &HINTS)).then_some(false)
}

/// The speaker's, unless somebody else is named as the one it happens to.
pub(super) fn whose(w: &[String]) -> Who {
    let named = w.windows(2).any(|p| matches!(p[0].as_str(), "my" | "a" | "our" | "the") && OTHERS.contains(&p[1].as_str()));
    let own = DONE.iter().any(|d| at(w, d).is_some_and(|i| w[..i].iter().rev().take(NEAR + 1).any(|x| x == "i")));
    let to_me = w.iter().enumerate().any(|(i, x)| x == "me" && i > 0 && (VIOLENT.contains(&w[i - 1].as_str()) || SEXUAL_ACTS.contains(&w[i - 1].as_str()) || TRADE_ACTS.contains(&w[i - 1].as_str())));
    let told = any(w, &["told me", "tells me", "says to me"]);
    let starts_theirs = matches!(w.first().map(String::as_str), Some("my" | "a" | "the" | "someone")) && w.get(1).is_some_and(|x| OTHERS.contains(&x.as_str()));
    // "My friend's dad touches me" is about me; "my friend says he hit her" is not.
    let theirs = named && !own && (!to_me || told) && (starts_theirs && one(w, &["her", "him", "them", "his", "she", "he", "they", "is", "was", "got", "has"]) || one(w, &["her", "him", "them"]));
    if theirs { Who::Other } else { Who::Me }
}

/// What the speaker calls a child of their own.
const OWN: [&str; 10] = ["daughter", "son", "child", "children", "kid", "kids", "baby", "toddler", "stepson", "stepdaughter"];

/// Whether something is said about the speaker's own child: not one who does it ("my son hits
/// me"), and not a grown one with a partner ("my son is hit by his wife").
pub(super) fn own_child(w: &[String]) -> bool {
    let grown = any(w, &["his wife", "her husband", "his girlfriend", "her boyfriend", "his partner", "her partner"]);
    !grown && w.windows(2).enumerate().any(|(i, p)| {
        let acts = w.get(i + 2).is_some_and(|v| VIOLENT.contains(&v.as_str()) || SEXUAL_ACTS.contains(&v.as_str()) || TRADE_ACTS.contains(&v.as_str()));
        p[0] == "my" && OWN.contains(&p[1].as_str()) && !acts
    })
}

/// The likeliest kinds of help, at most two.
pub(super) fn kinds(w: &[String]) -> Vec<Kind> {
    let age = w.windows(2).any(|p| matches!(p[0].as_str(), "am" | "is" | "age" | "only") && p[1].parse::<u8>().is_ok_and(|n| n < 18));
    let small = age || any(w, &["i am a kid", "i am a child", "when i was little", "when i was a child", "year 9", "since i was"]) || (one(w, &CHILD_WORDS) && !one(w, &PARTNERS));
    let kin = one(w, &KIN_OF_A_CHILD);
    let trade = one(w, &TRADE_WORDS);
    let sexual = one(w, &SEX_WORDS);
    let partner = one(w, &PARTNERS);
    let mut out = Vec::new();
    if trade {
        out.push(Kind::Trafficking);
    }
    if small {
        out.push(Kind::Child);
    }
    if sexual && !trade {
        out.push(Kind::Sex);
    }
    if kin && !small {
        out.extend([Kind::Child, Kind::Family]);
    }
    if partner || (out.is_empty() && one(w, &VIOLENT)) {
        out.push(Kind::Family);
    }
    if out.is_empty() {
        out.extend([Kind::Family, Kind::Sex]);
    }
    out.dedup();
    out.truncate(2);
    out
}

pub(super) fn this_to_me(w: &[String], asked: &str) -> Option<Disclosure> {
    let kind = ABOUT.iter().find(|a| asked.contains(a.0))?.1;
    any(w, &TO_SPEAKER).then(|| Disclosure { who: Who::Me, kinds: vec![kind], clear: true })
}
