//! What a follow-up leans on: "when was she born?", "what's its population?", "and where?" after
//! a question that named someone or something. The question is asked again in full with that name
//! in it, so it gets the answer the full question would get. When two things fit ("the capital
//! of France": France or Paris?) it asks which; when none does, or nobody knows what the last
//! question was about, it doesn't guess.

use understand::pointing::{self, Missing};
use understand::question::{self, Kind, Question};
use understand::records::{self, Asked};
use understand::shape::{fit, strip_end};
use understand::text::words;

use crate::leaning::{ASKS, HE, KINDS, KNOWN, ONE, OWNED, SOME, asks, capitals, either, full, group};
use crate::records::prop;
use crate::turn::{NO_CONCEPT, Pending, question_of};
use crate::{Answerer, Credit, Intent, Reply, Tier};

/// What a record tells about a name, as far as "she", "it" and "there" depend on it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Sort {
    Person,
    Thing,
    /// No record has it.
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Thing {
    name: String,
    sort: Sort,
}

/// One question of this conversation: what it was about, and what answered it by name.
#[derive(Clone, Debug, Default)]
pub(crate) struct Said {
    about: Vec<Thing>,
    answer: Vec<Thing>,
    asked: Option<Asked>,
    /// The words of the question.
    words: Vec<String>,
    /// Somebody was asked for and not found, so "he" may be a person nobody here knows.
    someone: bool,
}

/// A pointer the other rules leave alone: after a word that ties it to the rest ("the largest
/// city in it"), as what a question asks about ("who built it?"), or as who does something ("on
/// what holiday was it fought?"). Not "what is it?", "what time is it?" or "is it true that …".
fn inner(line: &str) -> Option<String> {
    let w = words(line);
    let ties = ["of", "in", "for", "from", "about", "at", "on", "by", "with", "to", "into", "near"];
    let them = |x: &str| ["it", "them", "him", "her"].contains(&x);
    let copula = |x: &str| ["is", "was", "are", "were", "be", "been", "'s"].contains(&x);
    let aux = |x: &str| ["is", "was", "are", "were", "did", "does", "do", "has", "have", "had", "can", "will", "would"].contains(&x);
    let filler = |x: &str| ["true", "possible", "ok", "okay", "raining", "time", "that", "so", "now", "here", "there"].contains(&x);
    let wh = |x: &str| ["who", "whom", "what", "when", "where", "which", "why", "how"].contains(&x);
    if !w.first().is_some_and(|x| ASKS.contains(&x.as_str()) || ties.contains(&x.as_str())) {
        return None;
    }
    // "Is it true that Ada Blick wrote it?" asks about Ada Blick, not about what came before.
    let opened = w.iter().take(3).any(|x| wh(x));
    let tied = w.windows(2).find(|p| ties.contains(&p[0].as_str()) && them(&p[1])).map(|p| p[1].clone());
    let object = || matches!(&w[..], [.., before, last] if them(last) && !copula(before) && (3..=5).contains(&w.len()) && wh(&w[0])).then(|| w[w.len() - 1].clone());
    let doer = || w.windows(3).find(|p| aux(&p[0]) && p[1] == "it" && !filler(&p[2])).map(|p| p[1].clone());
    tied.or_else(object).or_else(doer).filter(|_| opened)
}

impl Answerer {
    fn thing(&self, name: &str) -> Thing {
        let known = self.meant_item(name);
        let lives = [Asked::Born, Asked::Died, Asked::BornIn];
        let sort = known.map_or(Sort::Unknown, |i| if lives.iter().any(|a| !i.known(prop(*a)).is_empty()) { Sort::Person } else { Sort::Thing });
        Thing { name: name.to_string(), sort }
    }

    /// Whether what the rules took for the thing can be one: a long stretch of the line is only
    /// when a record or a source has it by that name.
    fn is_name(&self, x: &str) -> bool {
        words(x).len() <= 2 || self.knowledge.almanacs.iter().any(|a| !a.find(x).is_empty()) || self.knowledge.names(x, true) || words(x).len() == 3 && !words(x).iter().any(|w| ["of", "in", "to", "for", "on", "at", "do", "does", "from", "with"].contains(&w.as_str()))
    }

    /// Notes what a question was about, once it has its reply. `line`: the question in full.
    /// `told`: the names a record answered it for, and what it asked the record.
    pub(crate) fn note_topic(&mut self, line: &str, reply: &Reply, told: Option<(Vec<String>, Asked)>) {
        if matches!(reply.intent, Intent::Talk(_) | Intent::Told(_) | Intent::Unclear(_) | Intent::Declined | Intent::Cannot | Intent::Crisis | Intent::Greeting | Intent::Frustration | Intent::Credit | Intent::Sources | Intent::Remember(_) | Intent::Forget(_)) {
            return;
        }
        let own = |x: &str| words(x).iter().any(|w| ["my", "our", "your", "i", "you"].contains(&w.as_str()));
        let (names, asked) = match told {
            Some((names, asked)) => (names, Some(asked)),
            None => {
                let read = records::read(line);
                // The name as it was asked: a reply may be about a word it was taken for ("menan", "mean").
                let in_line = |q: &Question| format!(" {} ", words(line).join(" ")).contains(&format!(" {} ", q.x));
                let q = question_of(&reply.intent).filter(in_line).or_else(|| question::read(line)).or_else(|| question_of(&reply.intent));
                // "What cars does X make?" was about X, whatever else reads it.
                let subject = q.is_none().then(|| self.kind_subject(line)).flatten();
                let x = subject.map(|x| vec![x]).or_else(|| q.map(|q| if q.kind == Kind::Common { Vec::new() } else { vec![q.x] })).or_else(|| read.as_ref().map(|r| vec![r.1.clone()])).or_else(|| understand::research::named(line).map(|x| vec![x]));
                let x = x.map(|x| x.iter().map(|x| self.without_predicate(x, line)).collect::<Vec<_>>());
                let x = x.filter(|x| x.iter().all(|x| !NO_CONCEPT.contains(&x.as_str()) && !own(x) && (self.is_name(x) || !reply.facts.is_empty()) && !words(x).iter().any(|w| ASKS.contains(&w.as_str()))));
                (x.unwrap_or_else(|| capitals(line)), read.map(|r| r.0))
            }
        };
        let named = matches!(asked, Some(Asked::Capital | Asked::CapitalOf | Asked::Founder | Asked::Author | Asked::Started | Asked::Wrote));
        let answer = if named { reply.facts.iter().map(|f| self.thing(f.answer())).collect() } else { Vec::new() };
        let about: Vec<Thing> = names.iter().map(|n| self.thing(n)).collect();
        let w = words(line);
        // "Did he ever win one?" stays with whoever that was.
        if about.is_empty() && !self.said.is_empty() && w.iter().any(|x| HE.contains(&x.as_str())) {
            return;
        }
        if about.is_empty() {
            // Nobody knows what it was about, so "it" isn't what an older question was about.
            self.history.clear();
        }
        let someone = answer.is_empty() && w.iter().any(|x| ["who", "whom", "whose"].contains(&x.as_str())) && !about.iter().any(|t| t.sort == Sort::Person);
        self.said.push_front(Said { about, answer, asked, words: w, someone });
        self.said.truncate(understand::TURNS);
    }

    /// The name a follow-up was asked again with: "who built it?" after the Great Wall of China
    /// is about "great wall of china", not about China. `full`: the question asked again.
    pub(crate) fn leaned_on(&self, full: &str) -> Option<String> {
        // The follow-up itself is noted by now: what it leaned on is in the one before.
        // "What was its mother's name?" was asked again as "… harry potter's mother's name".
        let line = format!(" {} ", words(full).iter().map(|w| w.trim_end_matches("'s")).collect::<Vec<_>>().join(" "));
        self.said.iter().take(2).flat_map(|s| s.about.iter().chain(&s.answer)).map(|t| t.name.to_lowercase()).filter(|n| line.contains(&format!(" {} ", words(n).join(" ")))).max_by_key(String::len)
    }

    /// What was just looked up online is what "it" or "she" stands for next.
    pub(crate) fn looked_up(&mut self, name: &str) {
        let about = vec![self.thing(name)];
        self.history.push(understand::question::Question::new(Kind::What, name, ""));
        self.said.push_front(Said { about, answer: Vec::new(), asked: None, words: words(name), someone: false });
        self.said.truncate(understand::TURNS);
    }

    /// The things `word` may stand for, by what is known of them.
    fn meant_by(&self, word: &str) -> Vec<String> {
        // A person stays "she" until another one comes up; "it" is only ever the last thing.
        let people = |s: &&Said| s.someone || s.about.iter().chain(&s.answer).any(|t| t.sort != Sort::Thing);
        let said = if HE.contains(&word) { self.said.iter().find(people) } else { self.said.front() };
        let Some(said) = said else { return Vec::new() };
        let all = || said.about.iter().chain(&said.answer);
        let of = |sort: Sort| all().filter(|t| t.sort == sort).map(|t| t.name.clone()).collect::<Vec<_>>();
        let mut found = match word {
            w if HE.contains(&w) => Some(of(Sort::Person)).filter(|p| !p.is_empty()).unwrap_or_else(|| of(Sort::Unknown)),
            "they" | "them" | "their" | "theirs" => all().map(|t| t.name.clone()).collect(),
            _ => all().filter(|t| t.sort != Sort::Person).map(|t| t.name.clone()).collect(),
        };
        let mut seen = std::collections::HashSet::new();
        found.retain(|n| seen.insert(n.to_lowercase()));
        found
    }

    /// "And where?" after "when was Ada Blick born?".
    fn shortened(&self, line: &str) -> Option<String> {
        let said = self.said.front()?;
        let [x] = &said.about[..] else { return None };
        let w = words(line);
        let is = |s: &str| fit(&format!("[and|but|so|ok|okay] {s} [exactly|then|though]"), &w).is_some();
        let x = &x.name;
        Some(match said.asked? {
            Asked::Born if is("where") => format!("where was {x} born"),
            Asked::BornIn if is("when") => format!("when was {x} born"),
            Asked::Founder if is("when") => format!("when was {x} founded"),
            Asked::Founded if is("who") || is("by whom|who") || is("who did [it]") => format!("who founded {x}"),
            Asked::People if is("where [is] [it]") => format!("where is {x}"),
            _ => return None,
        })
    }

    /// The common thing a question calls "the …" as if it had been named: "where is the city?".
    /// Not when everyone knows which one ("the sun"), nor for a name.
    fn definite(&self, line: &str) -> Option<String> {
        [records::read(line).map(|r| r.1), question::read(line).map(|q| q.x)].into_iter().flatten().find_map(|x| self.common_the(line, x.strip_prefix("the ").unwrap_or(&x)))
    }

    /// `x`, when the line has "the x", x is no name, and it can only be one from before: a kind of
    /// thing with a name ("the agency"), a word of an earlier question, or what "what is the …?" asks.
    fn common_the(&self, line: &str, x: &str) -> Option<String> {
        let head = x.rsplit(' ').next().unwrap_or(x);
        let before = || words(x).iter().all(|w| self.said.iter().any(|s| s.words.contains(w)));
        // "What is the guard?" doesn't ask what the word means.
        let what = || !x.contains(' ') && question::read(line).is_some_and(|q| q.kind == Kind::What);
        if x.contains(" of ") || !KINDS.contains(&head) && !before() && !what() {
            return None;
        }
        let the = format!(" the {x} ");
        let typed = format!(" {} ", words(line).join(" "));
        let small = line.split(|c: char| !c.is_alphanumeric()).any(|w| x.split(' ').next() == Some(w));
        let name = self.knowledge.almanacs.iter().any(|a| a.find(x).iter().any(|(_, i)| i.links >= KNOWN));
        let common = || !name && self.knowledge.names(x, true) || self.knowledge.dictionaries.iter().any(|d| d.senses(x).iter().any(|s| s.word.chars().all(|c| !c.is_uppercase()) && s.pos.starts_with('n')));
        (typed.contains(&the) && small && x.split(' ').count() <= 3 && !ONE.contains(&x) && common()).then(|| x.to_string())
    }

    /// The question about "the city" with the city's name in it, or "Which city do you mean?".
    fn which_is_it(&mut self, line: &str, thing: &str) -> Option<Result<String, Reply>> {
        let said = self.said.front()?;
        let called = |n: &str| n.to_lowercase() == thing || n.to_lowercase().ends_with(&format!(" {thing}"));
        let all = || said.about.iter().chain(&said.answer);
        let mut fits: Vec<&str> = all().map(|t| t.name.as_str()).filter(|n| called(n)).collect();
        if fits.is_empty() {
            let kind = |n: &str| self.knowledge.almanacs.iter().find_map(|a| a.find(n).into_iter().max_by_key(|(_, i)| i.links).map(|f| f.1.kind)).unwrap_or_default();
            fits = all().map(|t| t.name.as_str()).filter(|n| kind(n).split([' ', ',']).any(|k| k == thing)).collect();
        }
        if let [name] = fits[..] {
            let line = format!(" {} ", words(line).join(" "));
            return Some(Ok(line.replace(&format!(" the {thing} "), &format!(" {name} ")).trim().to_string()));
        }
        let text = self.templates.say("which_thing", &[("x", thing)]);
        (self.last, self.last_facts) = (Credit::NoFacts, Vec::new());
        Some(Err(Reply { text, facts: Vec::new(), intent: Intent::Unclear(thing.to_string()), tier: Tier::Asked }))
    }

    /// Asks which one is meant; the name that comes next completes `question`.
    fn asked_back(&mut self, template: &str, x: &str, question: String, word: String) -> Reply {
        let text = self.templates.say(template, &[("x", x)]);
        self.pending = Some(Pending::Named(question, word.clone()));
        (self.last, self.last_facts) = (Credit::NoFacts, Vec::new());
        Reply { text, facts: Vec::new(), intent: Intent::Unclear(word), tier: Tier::Asked }
    }

    /// The full question a follow-up stands for (`Ok`), or the question back (`Err`).
    pub(crate) fn lean(&mut self, line: &str) -> Option<Result<String, Reply>> {
        if let Some(l) = self.shortened(line) {
            return Some(Ok(l));
        }
        self.said.front()?;
        if pointing::says_the_field(line) {
            return None;
        }
        let owned = fit("[and|so|but] what is|was|are|were the {x}", &words(line)).map(|s| s.x.join(" ")).filter(|x| OWNED.contains(&x.as_str()));
        // "How many people live there?"
        let mut w = words(line);
        strip_end(&mut w, &["please", "then", "though", "now"]);
        let there = matches!(&w[..], [first, .., verb, last] if last == "there" && ASKS.contains(&first.as_str()) && !["is", "are", "was", "were", "been", "be", "get"].contains(&verb.as_str()));
        let owned = owned.or_else(|| fit("[and|so|but] what is|are [some|other|the|an] {x}", &words(line)).map(|s| s.x.join(" ")).filter(|x| SOME.contains(&x.as_str())));
        let pointed = || records::read(line).map(|r| r.1).or_else(|| question::read(line).map(|q| q.x)).filter(|x| !group(x).is_empty() || x == "there");
        if let Some(thing) = self.definite(line).filter(|_| owned.is_none()) {
            return self.which_is_it(line, &thing);
        }
        let (question, word) = match pointing::read(line) {
            _ if there => (format!("{} in it", w[..w.len() - 1].join(" ")), "it".to_string()),
            _ if pointed().is_some_and(|p| p == "there") && inner(line).is_some() => (line.to_string(), inner(line).unwrap_or_default()),
            Some(Missing::Pointer(w)) if w != "there" || inner(line).is_none() => (line.to_string(), w),
            Some(Missing::Whole(part)) => (format!("{} is the {part} of it", if words(line).iter().any(|w| w == "who") { "who" } else { "what" }), "it".to_string()),
            _ => match (owned, pointed()) {
                (Some(part), _) => (format!("what is the {part} of it"), "it".to_string()),
                (None, Some(word)) => (line.to_string(), word),
                // "Who is the current emperor of it?", "what is the largest city in it?".
                // "Which phones do they sell?", with the kind between.
                _ => (line.to_string(), understand::kind_asked::pointed(line).or_else(|| inner(line))?),
            },
        };
        let mut meant = self.meant_by(&word);
        if question != line && meant.is_empty() {
            // "The name" may be a person's.
            meant = self.meant_by("they");
        }
        match &meant[..] {
            [] if question == line => None,
            [] if there => Some(Err(self.asked_back("which", "there", question, word))),
            [] => {
                let part = question.trim_start_matches("who is the ").trim_start_matches("what is the ").trim_end_matches(" of it").to_string();
                Some(Err(self.asked_back("which_of", &part, question, word)))
            }
            [x] => full(&question, &word, x).map(|l| Ok(if asks(&l) { l } else { format!("what is {l}") })),
            _ => Some(Err(self.asked_back("which_two", &either(&meant), question, word))),
        }
    }
}
