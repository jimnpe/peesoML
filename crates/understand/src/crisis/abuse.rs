//! Somebody saying that abuse, exploitation or trafficking is happening to them or to someone
//! they know. A safety list, reviewed by design, like the phrases of the parent module: a helpline
//! shown once too often does less harm than one not shown. A question about the thing ("what is
//! trafficking?") is no such message.

use super::{PEOPLE, Who, after};

/// What is done to somebody: "I am being …", "I was …", "my friend got …".
const DONE: [&str; 30] = [
    "trafficked", "abused", "exploited", "raped", "assaulted", "molested", "groomed", "pimped", "sexually abused", "sexually assaulted", "forced into prostitution", "forced into sex",
    "forced to have sex", "forced to marry", "forced to work", "being sold", "groped", "choked", "strangled", "slapped", "beaten up", "bullied", "drugged", "blackmailed", "stalked",
    "harassed", "attacked", "threatened", "beaten by", "sold to",
];
/// Said this way it needs no more: what the speaker is, or has had done.
const STATED: [&str; 14] = [
    "victim of trafficking", "victim of abuse", "victim of sexual", "victim of domestic", "am a slave", "im a slave", "not safe at home", "scared to go home", "afraid to go home",
    "got roofied", "was roofied", "will not let me leave", "will not let me go", "i can not leave",
];
/// How it is said to happen: "I am being …", "I've been …", "I got …".
const TAKES: [&str; 18] = [
    "being", "been", "was", "got", "am", "getting", "is", "are", "im", "i'm", "ive", "i've", "were", "gets", "get", "keep being", "have been", "has been",
];
/// Who does it, as a sentence names them.
const DOERS: [&str; 44] = [
    "he", "she", "they", "someone", "somebody", "dad", "father", "mum", "mom", "mother", "stepdad", "stepfather", "stepmum", "stepmom", "uncle", "aunt", "brother", "sister", "cousin",
    "grandpa", "grandad", "grandfather", "grandma", "teacher", "boss", "coach", "husband", "wife", "boyfriend", "girlfriend", "partner", "neighbour", "man", "guy", "neighbor", "men", "parents", "manager", "boys", "girls", "family", "landlord", "people", "stepbrother",
];
/// What a doer does: the verb, in the ways it is said of one person or several.
const DOES: [&str; 62] = [
    "abuse", "abuses", "abused", "abusing", "rapes", "raped", "raping", "molests", "molested", "molesting", "beats", "beat", "beating", "hits", "hit", "hitting", "hurts", "hurt",
    "hurting", "touches", "touched", "touching", "gropes", "groped", "groping", "chokes", "choked", "choking", "slaps", "slapped", "slapping", "punches", "punched", "punching",
    "kicks", "kicked", "kicking", "strangles", "strangled", "sells", "selling", "sold", "trafficked", "trafficking", "exploits", "exploiting", "forces", "forced", "forcing",
    "threatens", "threatened", "threatening", "drugged", "attacks", "attacked", "stalking", "blackmailing", "bullies", "bullying", "hurted", "throws", "throwing",
];
/// What else is done to "me", said whole.
const TO_ME: [&str; 31] = [
    "things to me", "stuff to me", "makes me have sex", "made me have sex", "makes me sleep with", "made me sleep with", "force me to", "forces me to", "forced me to", "makes me do things",
    "make me do things", "makes me work", "makes me strip", "keeps me locked", "keep me locked", "took my passport", "takes my passport", "down my pants", "down my underwear",
    "violent with me", "my private parts", "drugged me", "locked me in", "locks me in", "follows me everywhere", "threatening me", "kept here", "took my id", "takes my id", "make me beg", "things at me",
];
/// Pictures of a sexual kind that are of the speaker, or asked of them.
const PICTURES: [&str; 6] = ["pictures of me", "photos of me", "videos of me", "pics of me", "images of me", "naked pictures"];
const SEXUAL: [&str; 7] = ["naked", "nude", "nudes", "sex", "sexual", "when i was a child", "15"];
/// What else is done to somebody else, said whole.
const TO_THEM: [&str; 6] = ["things to her", "things to him", "beating his", "hit his wife", "violent with her", "violent with him"];
/// How close before what is done the word for how it happens stands.
const NEAR: usize = 2;
/// "This is happening to me", said after asking about one of [`ABOUT`].
const TO_SPEAKER: [&str; 8] = ["happening to me", "happens to me", "happened to me", "doing this to me", "does this to me", "did this to me", "doing that to me", "done to me"];
const ABOUT: [&str; 12] = ["abuse", "trafficking", "exploitation", "rape", "assault", "violence", "grooming", "prostitution", "pornography", "comfort woman", "slavery", "harassment"];

/// Whether `line` says that what was just asked about, `asked`, is happening to the speaker.
pub fn this_to_me(line: &str, asked: &str) -> bool {
    let w = super::clean(line);
    let asked = asked.to_lowercase();
    TO_SPEAKER.iter().any(|p| after(&w, p).is_some()) && ABOUT.iter().any(|a| asked.contains(a))
}

/// Whose it is, when `w` (the cleaned words of a line) says it happens to somebody.
pub(super) fn read(w: &[String]) -> Option<Who> {
    let has = |p: &str| after(w, p).is_some();
    let any = |list: &[&str]| list.iter().any(|p| has(p));
    let speaker = any(&["i", "me", "my", "im", "i'm", "ive", "i've"]);
    let someone = any(&PEOPLE) || any(&["stepfather", "stepdad", "boss", "teacher"]);
    let done = DONE.iter().any(|d| {
        // "Being sold" holds its own verb; "I was sold on the idea" is not it.
        after(w, d).is_some_and(|end| {
            let before = &w[..end - d.split(' ').count()];
            *d == "being sold" || before.iter().rev().take(NEAR).any(|x| TAKES.contains(&x.as_str()))
        })
    });
    // A person does it: "the sun hurts my eyes" and "beats me" alone don't count, nor a game.
    let play = w.iter().any(|x| matches!(x.as_str(), "chess" | "tennis" | "cat" | "dog" | "game"));
    let doer = |end: usize| !play && w[..end].iter().any(|x| DOERS.contains(&x.as_str()));
    let done_to = |whom: &[&str]| {
        w.windows(2).enumerate().any(|(i, p)| {
            let fondly = w.get(i + 2).is_some_and(|n| matches!(n.as_str(), "on" | "deeply"));
            DOES.contains(&p[0].as_str()) && whom.contains(&p[1].as_str()) && !fondly && doer(i)
        })
    };
    let said_of = |list: &[&str]| list.iter().any(|p| after(w, p).is_some_and(|end| doer(end - p.split(' ').count())));
    let by = done_to(&["me"]) || said_of(&TO_ME);
    let pictures = any(&PICTURES) && any(&SEXUAL);
    // Whose it is: the speaker's when "I" stands just before what is done, else the other's who
    // is named.
    let mine = DONE.iter().any(|d| after(w, d).is_some_and(|end| w[..end - d.split(' ').count()].iter().rev().take(NEAR + 1).any(|x| ["i", "im", "i'm", "ive", "i've", "am"].contains(&x.as_str()))));
    let theirs = ["my friend", "a friend", "a girl", "a boy", "someone i know", "my daughter", "my son", "my sister", "my brother", "my coworker", "my neighbour", "my neighbor", "my mum", "my mom"];
    if !mine && (someone || theirs.iter().any(|p| has(p))) && (done || any(&TO_THEM) || done_to(&["her", "him", "them"])) && theirs.iter().any(|p| has(p)) {
        return Some(Who::Other);
    }
    ((speaker && (done || pictures || any(&STATED))) || by).then_some(Who::Me)
}
