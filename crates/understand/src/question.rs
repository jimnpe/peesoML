//! The question types peesoML can answer, recognised in many wordings. A line is cleaned of
//! what carries no meaning (politeness, "do you know", "exactly"), then compared with a table
//! of general sentence shapes. The result says which plain question was meant; the answerer
//! asks itself that plain question.

use std::collections::HashSet;
use std::sync::LazyLock;

use crate::shape::{Shape, fit, strip_end, strip_start};
use crate::text::{phrase, words};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    What,
    UsedFor,
    Where,
    Effects,
    Causes,
    Opposite,
    Property,
    Common,
    WhatIf,
    Why,
}

/// A question peesoML can answer: its type and the concept or two it is about.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Question {
    pub kind: Kind,
    pub x: String,
    pub y: String,
}

impl Question {
    pub fn new(kind: Kind, x: &str, y: &str) -> Self {
        Self { kind, x: phrase(x), y: phrase(y) }
    }

    /// The plain wording the exact rules know.
    pub fn plain(&self) -> String {
        let (x, y) = (&self.x, &self.y);
        match self.kind {
            Kind::What => format!("what is {x}?"),
            Kind::UsedFor => format!("what is {x} used for?"),
            Kind::Where => format!("where is {x}?"),
            Kind::Effects => format!("what does {x} cause?"),
            Kind::Causes => format!("what causes {x}?"),
            Kind::Opposite => format!("what is the opposite of {x}?"),
            Kind::Property => format!("is {x} {y}?"),
            Kind::Common => format!("what do {x} and {y} have in common?"),
            Kind::WhatIf => format!("what happens if {x} stops working?"),
            Kind::Why => format!("why {x}?"),
        }
    }
}

/// Said before a question without changing it.
const OPENERS: [&str; 24] = [
    "hey", "hi", "hello", "so", "ok", "okay", "well", "um", "uh", "oh", "and", "but", "please", "actually", "just", "now",
    "then", "right", "peeso", "by the way", "quick question", "one more thing", "sorry", "also",
];
/// Asking politely, or saying that one wonders: the question itself follows.
const ASKING: [&str; 39] = [
    "can you tell me", "could you tell me", "can you please tell me", "could you please tell me", "would you tell me", "will you tell me",
    "can you explain", "could you explain", "can you please explain", "could you please explain", "can you say", "please tell me", "tell me", "explain", "do you know", "do you happen to know",
    "i would like to know", "i would love to know", "i want to know", "i need to know", "i wonder", "i was wondering", "i am wondering", "wondering",
    "i do not know", "i am not sure", "i forgot", "i am curious", "any idea", "any clue", "do you have any idea", "have you any idea", "remind me", "i have no idea",
    "let me know", "would you let me know", "could you let me know", "can you let me know", "please let me know",
];
/// The statement that follows is what is being asked about ("do you think ice is cold").
const CLAIMING: [&str; 16] = [
    "is it true that", "is it true", "is it right that", "is it correct that", "is it the case that", "would you say that", "would you say", "do you think that", "do you think",
    "do you believe", "i heard that", "i heard", "i read that", "someone told me that", "someone told me", "is it a fact that",
];
/// Said after a question without changing it.
const CLOSERS: [&str; 18] = [
    "please", "exactly", "then", "though", "anyway", "to me", "for me", "in simple words", "in simple terms", "in a nutshell", "again", "really", "actually", "thanks", "thank you", "do you know", "in general", "by the way",
];
/// Turning a statement into a question ("ice is cold, right?").
const TAGS: [&str; 12] = [
    "right", "correct", "yes", "is not it", "is it not", "are not they", "is that true", "is that right", "is that correct", "true or false", "or not", "no",
];
/// How often or how sure: no part of the concept.
const HOW_OFTEN: [&str; 10] = ["exactly", "usually", "normally", "generally", "typically", "really", "actually", "often", "always", "mostly"];

const HESITATING: [&str; 5] = ["um", "uh", "er", "erm", "hmm"];
/// Stand for no thing in particular.
const NOBODY: [&str; 10] = ["somebody", "someone", "anybody", "anyone", "everybody", "everyone", "nobody", "something", "anything", "nothing"];

use Kind::*;

/// The shapes, most specific first. The slots are the concepts.
const SHAPES: [(Kind, &str); 97] = [
    (Common, "what do|does {x} and {y} have in common"),
    (Common, "what do|does {x} have in common with {y}"),
    (Common, "what {x} and {y} have in common"),
    (Common, "what do|does {x} share with {y}"),
    (Common, "what do {x} and {y} share"),
    (Common, "what is similar|alike|common about|between|in|to {x} and {y}"),
    (Common, "what is the similarity|connection|link|relationship between {x} and {y}"),
    (Common, "what are the similarities|links|connections between {x} and {y}"),
    (Common, "what links|connects|unites|joins {x} and|with|to {y}"),
    (Common, "how are|is {x} and {y} alike|similar|related|connected|linked"),
    (Common, "how are|is {x} similar|related|connected|linked to {y}"),
    (Common, "how are|is {x} like {y}"),
    (Common, "in what way|ways are|is {x} and {y} alike|similar|related|the [same]"),
    (Common, "do|does {x} and {y} have anything|something in common"),
    (Common, "have {x} and {y} anything|something in common"),
    (Opposite, "[what|which] [word|is] [is|means] [the|an|a] opposite|reverse|antonym|contrary of|to|for {x}"),
    (Opposite, "give|tell|name [me] the|an|a opposite|reverse|antonym|contrary of|to|for {x}"),
    (Opposite, "what would|could be the|an opposite|reverse|antonym of|to|for {x}"),
    (Opposite, "what the opposite|reverse|antonym of {x} is"),
    (Opposite, "can|could you give|name [me] the|an|a opposite|reverse|antonym of|to|for {x}"),
    (Opposite, "{x} is|are the opposite|reverse|antonym of what"),
    (Opposite, "if something|someone|it is not {x} [then] what is|are|would it|they [be]"),
    (Opposite, "what is not {x}"),
    (UsedFor, "what do|does|can|could|would|should|might i|you|we|people|someone|one|they [ever] use {x} for|as"),
    (UsedFor, "what do|does|can|could|would|might i|you|we|people|someone|one|they [ever] do|make with {x}"),
    (UsedFor, "what is|are|was|were {x} good|useful|used|meant|made|designed|there for"),
    (UsedFor, "what is|are {x} for"),
    (UsedFor, "what {x} is|are [used|good|meant|made] for"),
    (UsedFor, "what is|are the use|uses|purpose|purposes|point|function|job|role of [having|using] {x}"),
    (UsedFor, "the use|uses|purpose|point|function of {x}"),
    (UsedFor, "what use|purpose is|are|does {x} [have|serve]"),
    (UsedFor, "what does {x} do"),
    (UsedFor, "how do|does|can|could i|you|we|people|someone|one use {x}"),
    (UsedFor, "how is|are {x} used"),
    (UsedFor, "what i|you|we|people|one can|could|would|should|might|to [use|do] [with] {x} [for|with]"),
    (UsedFor, "how {x} is|are used"),
    (UsedFor, "why do|does|would|should|might i|you|we|people|someone|anyone need|want|use|have|buy {x}"),
    (Where, "where do|does|can|could|would|should|might|to i|you|we|people|someone|one [normally|usually] find|see|get|buy|spot|keep|put {x}"),
    (Where, "where do|does|can|could|would|should|might i|you|we|people|someone|one look|search for {x}"),
    (Where, "where to|i|you find|look|get|see [can|for] {x}"),
    (Where, "where i|you|we|people|one can|could|would|should|might find|see|get|buy|look|spot [for] {x}"),
    (Where, "where {x} can|could|might|would be [found|seen|kept]"),
    (Where, "where is|are {x} found|kept|located|stored|seen|placed|put|situated"),
    (Where, "where {x} is|are|live|lives [found|kept|located]"),
    (Where, "where can|could|would|might|will|should {x} be [found|kept|located|seen|stored]"),
    (Where, "in|at what|which place|places|location|locations do|does|can|could|would i|you|we|people find|see|get {x}"),
    (Where, "in|at what|which place|places is|are {x} [found|kept]"),
    (Where, "what is|are [a] [good|likely|usual|the] [best] place|places|spot [to] [find|look|get|see] [for|of] {x}"),
    (Where, "what is|are the location|place|home of {x}"),
    (Where, "where do|does|can|could|would|should|might {x} live|go|stay|belong|grow|sit"),
    (Where, "where is|are {x}"),
    (Causes, "what is|are the [main|usual|likely] cause|causes|reason|reasons of|for|behind {x}"),
    (Causes, "what is|are behind {x}"),
    (Causes, "what is|are {x} caused by"),
    (Causes, "what [can|could|might|may|would|will] [be] cause|causes|causing|trigger|triggers|triggering|create|creates|produce|produces|provoke|provokes {x}"),
    (Causes, "what [can|could|might|may|would|will] lead|leads|leading to {x}"),
    (Causes, "what [can|could|might|may|would|will] result|results in {x}"),
    (Causes, "what [can|could|might|may|would|will] bring|brings on|about {x}"),
    (Causes, "what [can|could|might|may|would|will] make|makes {x} happen|occur|start"),
    (Causes, "why|how do|does|did|can|could|would {x} happen|occur|start|begin|arise|develop"),
    (Causes, "why is|are there {x}"),
    (Causes, "how|why {x} happens|happen|occurs|occur|starts|start|begins|begin"),
    (Causes, "what the cause|causes|reason of|for {x} is|are"),
    (Effects, "what is|are|can|could [be] the effect|effects|consequence|consequences|result|results|outcome|outcomes|impact of {x}"),
    (Effects, "what effect|effects|consequence|consequences|impact do|does|can|could|would {x} have"),
    (Effects, "what do|does|can|could|might|may|will|would {x} cause|trigger|create|produce|provoke"),
    (Effects, "what do|does|can|could|might|may|will|would {x} lead to"),
    (Effects, "what do|does|can|could|might|may|will|would {x} result|end in|with"),
    (Effects, "what do|does|can|could|might|may|will|would {x} bring [about|on]"),
    (Effects, "what do|does|can|could|might|may|will|would {x} do to you|me|us|people|someone|them"),
    (Effects, "what happens|happen|comes|follows|results [because|from|after|as] [a] [result|of|from] {x}"),
    (Effects, "what can|could|might|may|will|would happen|come|follow|result [because|from|after] [of] {x}"),
    (Effects, "what {x} causes|cause"),
    (WhatIf, "what happens|happened|if|breaks|stops|fails [if|when|working] {x} breaks|stops|fails|dies|disappears|broke|stopped|failed [working]"),
    (WhatIf, "what if|when|happens [if|when] {x} is|are|was|were gone|broken|removed|missing|down|off"),
    (WhatIf, "what would|will|could|might|can|happens [happen|break|stop|fail|go] [working|wrong] without {x}"),
    (WhatIf, "what if|happens|would [if|when|happen] [if] i|you|we|there do|did|had|have|is|was|were not|no [have] {x}"),
    (WhatIf, "what can|could would|not|i|you|we not|i|you|we do without {x}"),
    (WhatIf, "what can i|you|we not do without {x}"),
    (WhatIf, "what [things|else] needs|need|requires|require {x}"),
    (WhatIf, "what [things|else] depends|depend|relies|rely|runs on|upon {x}"),
    (WhatIf, "suppose|imagine|say {x} is|are|was|were gone|broken|removed|missing|down [what] [would] [happens|happen]"),
    (WhatIf, "suppose|imagine|say {x} breaks|stops|fails|dies|disappears [working] what [would] happens|happen"),
    (What, "what does|do|did {x} mean"),
    (What, "what is|are meant by {x}"),
    (What, "what kind|sort|type [of] [thing|things] is|are {x}"),
    (What, "what {x} is|are|means|mean"),
    (What, "what is|are|would|do [you] [say] [the] definition|meaning|description of {x}"),
    (What, "how do|does|would|should you|i|we|people|one define|describe|explain {x}"),
    (What, "[what] [is] [the|a|an] [short|brief|quick|simple|exact|dictionary] definition|meaning|explanation|description of|for|to {x} [is]"),
    (What, "what i|you|we|people mean by {x}"),
    (What, "what do|can|could you know|tell|say [me|us] about {x}"),
    (What, "give me [a|the|some] [quick|short|brief|simple] description|definition|explanation|summary|idea of {x}"),
    (What, "about|describe|define {x}"),
    (What, "{x} what is|are it|that|they|those"),
    (What, "who is|are a|an {x}"),
    (What, "what is|are {x}"),
];

static GRAMMAR: LazyLock<Vec<(Kind, Shape<'static>)>> = LazyLock::new(|| SHAPES.iter().map(|(k, s)| (*k, Shape::new(s))).collect());

/// Said before a word one asks about, no part of it ("what does the word churlish mean").
const NAMING: [&str; 12] = ["the word", "the term", "the phrase", "the expression", "the name", "the acronym", "this word", "word", "term", "a word", "the words", "something called"];

/// Every word the grammar uses, so not one that names the thing asked about.
pub(crate) static CUES: LazyLock<HashSet<&str>> = LazyLock::new(|| {
    let shapes = SHAPES.iter().flat_map(|(_, s)| s.split([' ', '|', '[', ']'])).filter(|w| !w.starts_with('{'));
    let around = [&OPENERS[..], &ASKING, &CLAIMING, &CLOSERS, &TAGS, &HOW_OFTEN, &HESITATING, &NOBODY, &NAMING, &OWN].into_iter().flatten().flat_map(|p| p.split(' '));
    shapes.chain(around).filter(|w| !w.is_empty()).collect()
});

/// Words that belong to the person, not to a concept: such a question is about the user's own
/// thing, which only personal memory can answer.
const OWN: [&str; 5] = ["my", "our", "your", "mine", "yours"];

/// The words of a line without what carries no meaning: "hey, can you tell me … please".
pub fn strip_talk(line: &str) -> Vec<String> {
    let mut w = words(line);
    strip_start(&mut w, &OPENERS);
    strip_end(&mut w, &CLOSERS);
    strip_start(&mut w, &ASKING);
    w
}

/// The question a line asks, in any wording the shapes cover.
pub fn read(line: &str) -> Option<Question> {
    let mut w = words(line);
    strip_start(&mut w, &OPENERS);
    strip_end(&mut w, &CLOSERS);
    let asked = strip_start(&mut w, &ASKING);
    if asked {
        strip_start(&mut w, &["if", "whether"]);
    }
    let claimed = strip_start(&mut w, &CLAIMING);
    let tagged = strip_end(&mut w, &TAGS);
    let last = w.last().cloned();
    w.retain(|x| !HOW_OFTEN.contains(&x.as_str()) && !HESITATING.contains(&x.as_str()));
    // "is ice always" is unfinished, and a line of nothing but such words is no question.
    if w.is_empty() || last.is_some_and(|l| HOW_OFTEN.contains(&l.as_str()) && w.len() < 3) {
        return None;
    }
    if asked && w[0] == "what" && w.len() == 1 {
        return None;
    }
    let found = GRAMMAR.iter().find_map(|(k, s)| s.fit(&w).map(|slots| (*k, slots)));
    let (kind, mut slots) = match found {
        Some(f) => f,
        // Told to explain a bare thing: "explain bread to me".
        None if asked && w.len() <= 3 && line_starts_explaining(line) => (What, fit("{x}", &w)?),
        None if asked || claimed || tagged => (Property, fit("{x} is|are {y}", &w)?),
        None => (Property, property(&w)?),
    };
    strip_start(&mut slots.x, &NAMING);
    let own = |v: &[String]| v.iter().any(|w| OWN.contains(&w.as_str()));
    if own(&slots.x) || own(&slots.y) {
        return None;
    }
    let q = Question::new(kind, &slots.x.join(" "), &slots.y.join(" "));
    (!q.x.is_empty()).then_some(q)
}

fn line_starts_explaining(line: &str) -> bool {
    let w = words(line);
    w.iter().any(|x| x == "explain" || x == "describe")
}

/// "is ice cold", "are the lamps bright": the last word is the property, unless a determiner
/// starts it ("is a cat an animal").
fn property(w: &[String]) -> Option<crate::shape::Slots> {
    fit("is|are {x} a|an {y}", w).or_else(|| {
        let mut s = fit("is|are {x}", w)?;
        (s.x.len() > 1).then(|| {
            s.y = vec![s.x.pop().expect("two words")];
            s
        })
    })
}
