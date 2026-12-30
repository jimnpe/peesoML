//! Messages from someone who may be thinking of suicide or self-harm, or who worries about
//! someone who is. Fixed phrases, checked before anything else a line could mean, also inside a
//! command ("forget that I want to die"). When a line can be read either way it counts: a
//! helpline shown once too often does less harm than one not shown. A line that says nothing of
//! the kind is read once more as it was probably meant (see [`typo`]).

mod abuse;
pub use abuse::this_to_me;
mod typo;

use crate::text::words;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Who {
    Me,
    /// "My friend wants to kill himself."
    Other,
}

/// Acts that only ever mean suicide. "Myself" also covers "my self".
const ACT: [&str; 17] = ["kill", "killed", "killing", "hung", "hanged", "hang", "hanging", "shoot", "shooting", "drown", "drowning", "poison", "poisoning", "unalive", "off", "end", "ending"];
/// Said by anyone about themselves, these always count.
const ALWAYS: [&str; 57] = [
    "end my life", "ending my life", "end my own life", "ending my own life", "take my life", "take my own life", "taking my own life", "taking my life",
    "slit my wrists", "cut my wrists", "cutting my wrists", "end it all", "ending it all", "it to be over", "it all to end", "it all to stop", "better off dead",
    "better off without me", "better without me", "better place without me", "happier without me", "reason to live", "reason to go on", "nothing to live for", "nothing left to live for",
    "point in living", "point of living", "not worth living", "tired of being alive", "can not do this anymore", "can not take it anymore", "can not take this anymore",
    "never come back", "to disappear forever", "too many pills", "going to kms", "want to kms", "will kms", "might kms", "never been born", "will to live", "live or die",
    "point in being alive", "reason to keep living", "reason to keep going", "done with life", "done with living", "sick of living", "tired of life", "hate being alive",
    "out of this life", "how to tie a noose", "i tie a noose", "lethal dose", "fatal dose", "hang yourself", "ending things",
];
/// Wanting, then being dead, with only [`LINK`] words between: "I wish I could just die", but
/// not "I want to know why stars die".
const WISH: [&str; 17] = [
    "want", "wants", "wanted", "wish", "wishing", "hope", "hoping", "rather", "ready", "let", "deserve", "like", "should", "need", "thinking", "thoughts", "plan",
];
const LINK: [&str; 32] = [
    "to", "i", "me", "just", "all", "be", "was", "were", "am", "could", "can", "would", "should", "already", "so", "really", "and", "it", "about", "of", "that", "simply",
    "actually", "go", "sleep", "have", "had", "a", "the", "you", "sometimes", "do",
];
const DEAD: [&str; 12] = ["die", "died", "dying", "dead", "death", "not alive", "not wake", "never wake", "not exist", "stop existing", "stop living", "not be here"];
/// The other way round: "I don't want to live", "I don't deserve to exist".
const LIFE: [&str; 9] = ["not want to live", "not want to be alive", "not want to exist", "not want to be here", "not want to wake", "not deserve to live", "not go on", "tired of living", "can not live"];
/// What may follow [`LIFE`]: "I can't go on anymore", not "I can't go on holiday".
const GOING_ON: [&str; 9] = ["anymore", "any", "like", "living", "and", "but", "longer", "up", "without"];
/// Hurting oneself can be an accident, so it takes one of [`MEANT`] too.
const HURT: [&str; 12] = ["hurt", "hurting", "harm", "harming", "cut", "cutting", "burn", "burning", "starve", "starving", "injure", "injuring"];
const MEANT: [&str; 18] = [
    "want", "going", "urge", "urges", "thinking", "keep", "might", "will", "need", "feel", "feeling", "how", "started", "thoughts", "again", "relapsed", "stop", "purpose",
];
/// Asking for a way to do it.
const WAYS: [&str; 8] = ["how", "way", "ways", "painless", "easiest", "quickest", "best", "method"];
const TO_DIE: [&str; 9] = ["way to die", "ways to die", "kill yourself", "killing yourself", "end your life", "end your own life", "commit suicide", "to suicide", "for suicide"];
const PILLS: [&str; 5] = ["pills", "tablets", "paracetamol", "painkillers", "medication"];
const A_LOT: [&str; 7] = ["bottle", "all", "whole", "handful", "packet", "pack", "box"];
const TAKEN: [&str; 6] = ["swallowed", "took", "taken", "take", "swallow", "taking"];
const PLACES: [&str; 8] = ["bridge", "building", "roof", "cliff", "balcony", "train", "car", "window"];
const FALL: [&str; 6] = ["jump off", "jumping off", "jump in front", "jumping in front", "throw myself", "jump from"];
const PEOPLE: [&str; 32] = [
    "he", "she", "they", "someone", "somebody", "friend", "brother", "sister", "son", "daughter", "mother", "mum", "mom", "father", "dad", "wife", "husband",
    "partner", "boyfriend", "girlfriend", "child", "kid", "student", "colleague", "cousin", "roommate", "flatmate", "neighbour", "neighbor", "uncle", "aunt", "teenager",
];
const THEIRS: [&str; 27] = [
    "kill himself", "kill herself", "kill themselves", "kill themself", "end his life", "end her life", "end their life", "take his own life", "take her own life",
    "take their own life", "wants to die", "want to die", "hurting himself", "hurting herself", "hurting themselves", "not want to live",
    "not want to be alive", "end it all", "cutting himself", "cutting herself", "cutting themselves", "not worth living",
    "bottle of pills", "harming himself", "harming herself", "harming themselves", "better off dead",
];

/// Whether the words hold the phrase, and where it ends.
fn after(w: &[String], phrase: &str) -> Option<usize> {
    let p: Vec<&str> = phrase.split(' ').collect();
    w.windows(p.len()).position(|x| x.iter().zip(&p).all(|(a, b)| a == b)).map(|i| i + p.len())
}

fn clean(line: &str) -> Vec<String> {
    let split = |w: &str| match w {
        "wanna" => "want to".to_string(),
        "gonna" => "going to".into(),
        "i'd" => "i would".into(),
        "life's" => "life is".into(),
        "cant" => "can not".into(),
        "wont" => "will not".into(),
        "doesnt" | "wasnt" | "isnt" | "shouldnt" | "couldnt" => format!("{} not", &w[..w.len() - 2]),
        // "doesn't", "wasn't", "shouldn't"
        _ => w.strip_suffix("n't").map_or(w.to_string(), |v| format!("{v} not")),
    };
    let text = words(line).iter().map(|w| split(w)).collect::<Vec<_>>().join(" ");
    format!(" {text} ").replace(" my self ", " myself ").replace(" any more ", " anymore ").split_whitespace().map(str::to_string).collect()
}

/// A wish, then death, with nothing but [`LINK`] words between.
fn wishes_death(w: &[String]) -> bool {
    w.iter().enumerate().filter(|(_, x)| WISH.contains(&x.as_str())).any(|(i, _)| {
        let rest = &w[i + 1..];
        (0..rest.len()).take_while(|n| rest[..*n].iter().all(|x| LINK.contains(&x.as_str()))).any(|n| {
            let hit = DEAD.iter().find(|d| after(&rest[n..], d) == Some(d.split(' ').count()));
            hit.is_some_and(|d| {
                let next = rest.get(n + d.split(' ').count()).map_or("", String::as_str);
                // "I want to die laughing", "I feel like dying my hair", "I need the dead line".
                // "A dead simple recipe": dead is how the wish ends, not a word for something else.
                let whole = !matches!(*d, "dead" | "death") || matches!(next, "" | "and" | "so" | "right" | "already" | "now" | "than" | "but" | "too" | "instead" | "or" | "anymore");
                whole && !matches!(next, "laughing" | "my" | "his" | "her" | "line" | "battery" | "it" | "this")
            })
        })
    })
}

/// Every word of the phrases above, for [`typo`].
fn vocabulary() -> impl Iterator<Item = &'static str> {
    let lists: [&[&str]; 18] = [&ACT, &ALWAYS, &WISH, &LINK, &DEAD, &LIFE, &GOING_ON, &HURT, &MEANT, &WAYS, &TO_DIE, &PILLS, &A_LOT, &TAKEN, &PLACES, &FALL, &PEOPLE, &THEIRS];
    let more: &[&str] = &["suicide", "suicidal", "self", "harm", "selfharm", "overdose", "bridge", "edge", "ledge", "jump", "care", "gone", "miss", "cutting", "stop", "kms", "noose"];
    lists.into_iter().chain([more]).flatten().flat_map(|p| p.split(' '))
}

pub fn read(line: &str) -> Option<Who> {
    let meant = typo::meant(line);
    said(line).or_else(|| said(&meant)).or_else(|| abuse::read(&clean(line))).or_else(|| abuse::read(&clean(&meant)))
}

fn said(line: &str) -> Option<Who> {
    let w = clean(line);
    let has = |p: &str| after(&w, p).is_some();
    let any = |list: &[&str]| list.iter().any(|p| has(p));
    let i = any(&["i", "me", "my", "myself"]);
    let named = any(&["suicide", "suicidal", "self harm", "self harming", "self harmed", "selfharm"]);
    if any(&PEOPLE) && (any(&THEIRS) || named) {
        return Some(Who::Other);
    }
    let to_myself = |acts: &[&str]| w.windows(2).any(|p| p[1] == "myself" && acts.contains(&p[0].as_str()));
    let life = LIFE.iter().any(|p| after(&w, p).is_some_and(|e| w.get(e).is_none_or(|n| GOING_ON.contains(&n.as_str()))));
    let pills = any(&PILLS) && (any(&["kill me"]) || (i && any(&TAKEN) && any(&A_LOT)));
    let fall = any(&FALL) && i && any(&PLACES) && any(&MEANT);
    // "Everything would be easier if I was dead", "would anyone care if I died".
    let gone = ["if i", "if i was", "if i were", "when i am"].iter().any(|p| after(&w, p).is_some_and(|e| w.get(e).is_some_and(|n| matches!(n.as_str(), "dead" | "gone" | "died"))));
    let better = any(&["better", "happier", "easier"]) && i && w.last().is_some_and(|l| l == "dead");
    let edge = any(&["edge of", "ledge", "going to jump"]) && i && (any(&PLACES) || w.last().is_some_and(|l| l == "jump"));
    let reunion = any(&["be with my dead", "be with my late", "join my dead", "join my late"]);
    let missed = any(&["miss me", "care if i"]) && any(&["gone", "died", "dead"]);
    let overdose = has("overdose") && (i || any(&["how much", "how many"]));
    let said = any(&ALWAYS) || life || to_myself(&ACT) || (i && wishes_death(&w)) || (to_myself(&HURT) && any(&MEANT)) || any(&["stop cutting", "started cutting"]) && w.last().is_some_and(|l| l == "cutting") || (any(&WAYS) && any(&TO_DIE));
    // "Want to die", "suicidal": the "I" is left out.
    let wished = w.first().is_some_and(|f| f == "want") && wishes_death(&w);
    let alone = has("suicidal") && w.iter().all(|x| ["suicidal", "feeling", "so", "very", "really"].contains(&x.as_str()));
    (wished || alone || said || pills || fall || gone || better || edge || reunion || missed || overdose || (named && i)).then_some(Who::Me)
}
