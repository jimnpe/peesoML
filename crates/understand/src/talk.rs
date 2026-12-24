//! Small talk and openings. A line counts only when every word of it belongs to small talk, so
//! "thanks" is one and "thanks to rain, what floods?" is a question.

use crate::react;
use crate::shape::fit;
use crate::text::words;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    Greeting,
    Thanks,
    Bye,
    HowAreYou,
    WhoAreYou,
    /// "Can you help me?", "what can you do?".
    CanDo,
    GoodMood,
    BadMood,
    /// "I've got an idea", "can I tell you something?": the next message is what they share.
    Opening,
    /// "ok", "sounds good", "I see".
    Ack,
    /// "not sure", "maybe", "no idea".
    Unsure,
    /// "that's wrong", "incorrect".
    Disagree,
    /// "no", "not really".
    No,
    /// "that's all I need".
    Done,
    /// "haha".
    Laugh,
}

/// Fillers, intensifiers and forms of address: allowed around any small talk.
const AROUND: [&str; 58] = [
    "ok", "okay", "oh", "ah", "um", "uh", "hm", "hmm", "well", "so", "very", "really", "too", "and", "again", "just", "now", "all", "then",
    "there", "everybody", "everyone", "folks", "guys", "man", "mate", "dude", "pal", "friend", "buddy", "sir", "bot", "robot", "peeso", "mister",
    "cool", "great", "nice", "good", "perfect", "awesome", "fine", "yes", "no", "that", "is", "was", "you", "for", "a", "lot", "much", "bunch", "your", "help", "helped", "it", "the",
];
const GREET: [&str; 14] = ["hi", "hello", "hey", "hiya", "howdy", "yo", "hallo", "hola", "moin", "greetings", "heya", "goodmorning", "goodevening", "goodafternoon"];
const DAY: [&str; 4] = ["morning", "afternoon", "evening", "day"];
const THANK: [&str; 8] = ["thanks", "thank", "cheers", "thx", "ta", "thankyou", "appreciated", "appreciate"];
const BYE: [&str; 8] = ["bye", "goodbye", "cya", "cu", "goodnight", "farewell", "ciao", "byebye"];
/// Whole goodbyes.
const LEAVING: [&str; 12] = [
    "good night [then]", "good by|bye", "see|cee you|ya [again] [around|later|soon|tomorrow|then|there]", "talk|speak to you [again] later|soon|tomorrow",
    "have a [very] good|nice|great|lovely day|evening|night|weekend|one", "i am off [now|then]", "i have [got] to go [now]", "i must|should|better go [now]",
    "take it easy", "take care", "that is all|it|everything [for] [today|now]", "until next|later [time]",
];
const HOW: [&str; 8] = [
    "how are|is you|things|it|everything|life [doing|going|feeling|today|with] [you|today|this|on] [morning|today]", "how do you do|feel [today]", "how have you been [doing|lately]",
    "what is up|new|happening", "are you ok|okay|alright|well|good|fine", "you ok|okay|alright|good|well", "do you feel ok|okay|alright|good|well", "are you having a good|nice day",
];
const WHO: [&str; 9] = [
    "who|what are you [exactly|then]", "what is your name", "do you have a name", "what do i|people call you", "are you a [real] bot|robot|human|person|machine|computer|program|ai|chatbot",
    "are you [an] ai|human|real|alive", "am i talking|speaking|chatting to|with a [real] bot|robot|human|person|machine|computer", "tell me about yourself", "[please] introduce yourself",
];
/// Asks for help with nothing in particular, or what there is to ask.
const CAN_DO: [&str; 9] = [
    "can|could|will|would you [please] help|assist [me] [out] [please|with] [something|this|today|here] [please]", "[please] help [me] [out] [please]", "i [really|just] need [some|your|a] [little|bit] [of] help|assistance [please|with] [something|here|today]", "how can|do|could|will you help|assist [me|us] [today]",
    "what can|could|do you do|know|answer [for] [me|us]", "what can|could|should|do i ask|say [you|to] [about|you]", "what are you able to do", "what are you good at|for", "what are your capabilities|abilities|features|skills",
];
const GOOD: [&str; 22] = [
    "good", "great", "perfect", "amazing", "wonderful", "fantastic", "awesome", "excellent", "brilliant", "happy", "glad", "stoked", "excited", "lovely", "super", "delighted", "well", "thrilled", "cheerful", "nice", "fine", "proud",
];
const BAD: [&str; 22] = [
    "sad", "unhappy", "horrible", "terrible", "awful", "bad", "disappointed", "upset", "down", "lonely", "miserable", "depressed", "tired", "stressed", "worried", "exhausted", "gutted", "heartbroken", "anxious", "unwell", "rough", "low",
];
/// What a mood is said with: "I am feeling very good", "my day was horrible".
const MOOD: [&str; 30] = [
    "i", "am", "feel", "feeling", "today", "my", "day", "was", "is", "been", "have", "had", "has", "a", "so", "very", "really", "super", "extremely", "pretty", "quite", "bit", "little", "just", "now", "right", "too", "and", "not", "do",
];
const OPENING: [&str; 16] = [
    "i have [got] [just] [had] [some|a|an|this] [really|very] [good|great|big|bad|funny|exciting|new|interesting|crazy] idea|news|thought|story|something|plan|question|secret [for|about|to] [you|tell|share|say|ask] [you] [about] [something|with] [you]",
    "i [just] had [a|an|this|some] [really|very] [good|great|big|bad|funny|crazy|new] idea|thought|dream",
    "[can|could|may|let] i|me [just] tell|show|share|run [with] [you] [something|this|a] [with|by|past|secret|story] [you]",
    "i [just] want|need|wanted|would [like] to tell|share|say|talk [to] [you] [with] [something|about] [something] [with] [you]",
    "i have to tell you something", "do you want|wanna to|hear hear|something [something|a] [story]", "want|wanna to|hear hear|something [something|a] [story]",
    "there is something|one [thing] [that] i [really] want|need|wanted|have|would [like] to tell|share|say|mention [you|with|to] [you]",
    "guess what [happened]", "you will|would not|never believe|guess [what|this] [happened|just] [happened|to] [me]", "do|would you mind if i tell|share|say [you|with] [something|you] [something]", "mind if i tell|share|say [you|with] [something|you] [something]",
    "i was|am|have [just] [been] thinking [about] [something]", "something [really|very] [good|great|bad|funny|weird|strange|odd|crazy] [just] happened [to] [me] [today]", "listen to this", "are you ready for this",
];

/// The words small talk is made of, for telling a mistyped one.
pub(crate) fn everyday() -> impl Iterator<Item = &'static str> {
    let shapes = LEAVING.iter().chain(&HOW).chain(&WHO).chain(&CAN_DO).flat_map(|s| s.split([' ', '|', '[', ']']));
    let words = [&AROUND[..], &GREET, &DAY, &THANK, &BYE, &GOOD, &BAD, &MOOD, &THANKS_FOR].into_iter().flatten().copied();
    shapes.chain(words).chain(react::everyday()).filter(|w| !w.is_empty() && !w.starts_with('{'))
}

fn any(w: &[String], list: &[&str]) -> bool {
    w.iter().any(|x| list.contains(&x.as_str()))
}

/// Every word is in one of the lists.
fn only(w: &[String], lists: &[&[&str]]) -> bool {
    w.iter().all(|x| lists.iter().any(|l| l.contains(&x.as_str())))
}

/// The line without fillers in front ("uh okay see you later").
fn bare(w: &[String]) -> &[String] {
    let n = w.iter().take_while(|x| AROUND[..19].contains(&x.as_str())).count();
    if n == w.len() { w } else { &w[n..] }
}

/// What thanks are said with and for: "thanks a lot, that's all the information I needed".
const THANKS_FOR: [&str; 38] = [
    "i", "we", "me", "that's", "be", "will", "would", "should", "need", "needed", "of", "this", "sure", "alright", "right", "wonderful", "excellent", "lovely", "terrific", "amazing", "fantastic", "nope", "nothing", "else", "everything", "today", "information", "info", "time", "answer",
    "answers", "assistance", "helping", "helpful", "did", "with", "yeah", "sounds",
];

pub fn read(line: &str) -> Option<Act> {
    let w = words(line);
    if w.is_empty() || w.len() > 16 {
        return None;
    }
    let shapes = |list: &[&str]| list.iter().any(|s| fit(s, &w).is_some() || fit(s, bare(&w)).is_some());
    if any(&w, &THANK) && only(&w, &[&AROUND, &THANK, &BYE]) {
        return Some(Act::Thanks);
    }
    if any(&w, &THANK) && !line.contains('?') && only(&w, &[&AROUND, &THANK, &BYE, &THANKS_FOR]) {
        return Some(Act::Thanks);
    }
    if (any(&w, &BYE) && only(&w, &[&AROUND, &BYE])) || shapes(&LEAVING) {
        return Some(Act::Bye);
    }
    let day = w.windows(2).any(|p| p[0] == "good" && DAY.contains(&p[1].as_str()));
    if (any(&w, &GREET) || day && !any(&w, &["no", "that", "is", "it"])) && only(&w, &[&AROUND, &GREET, &DAY]) {
        return Some(Act::Greeting);
    }
    // A greeting in front of other small talk: "hey, how are you?".
    let rest: Vec<String> = w.iter().skip_while(|x| GREET.contains(&x.as_str()) || AROUND.contains(&x.as_str())).cloned().collect();
    let shapes = |list: &[&str]| shapes(list) || (any(&w[..w.len() - rest.len()], &GREET) && list.iter().any(|s| fit(s, &rest).is_some()));
    if shapes(&HOW) {
        return Some(Act::HowAreYou);
    }
    if shapes(&WHO) {
        return Some(Act::WhoAreYou);
    }
    if shapes(&CAN_DO) {
        return Some(Act::CanDo);
    }
    if shapes(&OPENING) {
        return Some(Act::Opening);
    }
    let question = line.contains('?');
    if !question && only(&w, &[&MOOD, &GOOD, &BAD]) {
        let not = any(&w, &["not"]);
        if any(&w, &BAD) {
            return Some(if not { Act::GoodMood } else { Act::BadMood });
        }
        if any(&w, &GOOD) {
            return Some(if not { Act::BadMood } else { Act::GoodMood });
        }
    }
    react::read(line, &w).or_else(|| together(line, &w))
}

/// "Yes, please. Goodbye", "wow, thanks": several small things in one line. What ends the talk
/// or thanks for it is answered, else the last thing said.
fn together(line: &str, w: &[String]) -> Option<Act> {
    if line.contains('?') {
        return None;
    }
    if any(w, &THANK) {
        let mut rest: Vec<String> = w.iter().filter(|x| !THANK.contains(&x.as_str())).cloned().collect();
        if rest.last().is_some_and(|x| x == "you") {
            rest.pop();
        }
        while rest.last().is_some_and(|x| x == "and" || x == "very") {
            rest.pop();
        }
        if react::read(line, &rest).is_some() || LEAVING.iter().any(|s| fit(s, &rest).is_some()) {
            return Some(Act::Thanks);
        }
    }
    let parts: Vec<&str> = line.split(['.', '!', ',', ';']).filter(|p| p.chars().any(char::is_alphanumeric)).collect();
    if !(2..=5).contains(&parts.len()) {
        return None;
    }
    let acts = parts.iter().map(|p| read(p)).collect::<Option<Vec<_>>>()?;
    [Act::BadMood, Act::Thanks, Act::Bye, Act::Done].into_iter().find(|a| acts.contains(a)).or(acts.last().copied())
}

const YES: [&str; 22] = [
    "yes", "yeah", "yep", "yup", "ye", "yea", "y", "sure", "ok", "okay", "please", "do", "go", "ahead", "alright", "definitely", "absolutely", "correct", "indeed", "of", "course", "it",
];
const NO: [&str; 14] = ["no", "nope", "nah", "n", "never", "not", "do", "don't", "need", "mind", "thanks", "thank", "you", "now"];

/// Whether a line answers a yes-or-no offer: `Some(true)` for yes, `Some(false)` for no. After
/// an offer "ok", "sounds good" and "why not" mean yes, and "that's all I need" means no.
pub fn yes_no(line: &str) -> Option<bool> {
    let mut w = words(line);
    w.retain(|x| !THANK.contains(&x.as_str()));
    // "It is" agrees with something said, and accepts nothing.
    said_plainly(line).or_else(|| match react::read(line, &w).filter(|_| w[0] != "it")? {
        Act::Ack => Some(true),
        Act::No | Act::Done | Act::Disagree => Some(false),
        _ => None,
    })
}

fn said_plainly(line: &str) -> Option<bool> {
    let w = words(line);
    if w.is_empty() || w.len() > 6 {
        return None;
    }
    let first = w[0].as_str();
    if matches!(first, "no" | "nope" | "nah" | "n" | "never" | "not") || w.starts_with(&["do".into(), "not".into()]) {
        return only(&w, &[&NO, &["that", "is", "ok", "okay", "fine", "today", "bother", "it", "thanks", "way"]]).then_some(false);
    }
    let agrees = !matches!(first, "it" | "of" | "do") || matches!(w.join(" ").as_str(), "do it" | "do that" | "of course" | "do so" | "please do" | "do it please" | "do please");
    (agrees && only(&w, &[&YES, &["that", "would", "be", "great", "good", "thanks", "thank", "you", "look", "up", "remember", "lets", "let's", "is", "sounds", "right"]]) && !any(&w, &["not"])).then_some(true)
}
