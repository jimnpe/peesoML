//! The faithfulness check (Phase 3). A sentence passes only when:
//! - every required word is there (each name and number, each credit marker, and the hedge,
//!   modal and negation words of `required.txt`);
//! - it adds nothing: every other word is a function word, a word of the frame's names (or
//!   their plural or lemma), or on the allowed phrasing list for that kind of frame; when the
//!   concept memory is loaded, the sentence is re-encoded with the matcher and a word that
//!   maps to one of the frame's concepts counts as the frame's;
//! - it adds no number, no credit marker, no hedge to a plain fact and no negation the frame
//!   doesn't have.
//!
//! A profanity or adult-factual word passes only when it is in the frame and the account on
//! this device allows it (content levels).
//!
//! Phrase rules (`spans`): every frame name is said whole, in a sentence whose skeleton is a
//! fact span seen in training for that kind of frame; no fragment, no repeated name or clause.
//!
//! It also flags (without rejecting) two grammar faults for the next data pass: "a"/"an"
//! before a mass noun ("a meltwater") and a capital on a common word ("Chlorine").

use std::collections::HashSet;

use wonder::encode::lemma::lemma_candidates;
use wonder::encode::matcher::match_paragraph;
use wonder::encode::memory::ConceptMemory;
use wonder::encode::tokens::is_stopword;

use crate::Frame;
use crate::allowed::Allowed;
use crate::frame::Confidence;
use crate::grammar::Grammar;
use crate::nn::vocab::tokens;
use crate::required::{Rules, has, missing, required};

const HEDGES: [&str; 7] = ["probably", "likely", "maybe", "perhaps", "might", "think", "guess"];
const PREPOSITIONS: [&str; 12] = ["in", "of", "from", "near", "on", "for", "with", "where", "that", "who", "at", "by"];
const NEGATIONS: [&str; 8] = ["not", "no", "never", "nothing", "isn't", "aren't", "can't", "don't"];

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Verdict {
    /// Why it fails; empty when it passes.
    pub reasons: Vec<String>,
    /// Grammar faults noted for the data, not failures.
    pub flags: Vec<String>,
}

impl Verdict {
    pub fn ok(&self) -> bool {
        self.reasons.is_empty()
    }
}

pub struct Checker {
    pub rules: Rules,
    pub allowed: Allowed,
    pub memory: Option<ConceptMemory>,
    pub grammar: Option<Grammar>,
    /// Content lists and what this account on this device may see: a profanity or
    /// adult-factual word passes only when the frame has it and the allowance allows it.
    pub content: Option<(content::Lists, content::Allowance)>,
    /// Fact spans learned from training (`spans.tsv`): when loaded, each sentence of the reply
    /// must be a known span for this kind of frame. The phrase rules run either way.
    pub spans: Option<crate::spans::Spans>,
}

impl Checker {
    pub fn check(&mut self, f: &Frame, sentence: &str) -> Verdict {
        let mut v = Verdict::default();
        let words = tokens(sentence);
        let groups = required(f, &self.rules);
        for g in missing(&words, &groups) {
            v.reasons.push(format!("missing: {}", g.iter().map(|a| a.join(" ")).collect::<Vec<_>>().join(" | ")));
        }
        // The frame's own words, their plurals and lemmas.
        let mut own: HashSet<String> = HashSet::new();
        for g in &groups {
            for alt in g {
                own.extend(alt.iter().cloned());
            }
        }
        for c in f.concepts() {
            own.extend(tokens(f.say(c)));
        }
        let markers: Vec<&String> = words.iter().filter(|w| w.starts_with("{credit")).collect();
        for m in &markers {
            if !own.contains(*m) {
                v.reasons.push(format!("credit marker not in the frame: {m}"));
            } else if markers.iter().filter(|x| x == &m).count() > 1 {
                v.reasons.push(format!("credit marker twice: {m}"));
                break;
            }
        }
        let hedged = matches!(f.confidence, Confidence::Probably | Confidence::Unsure);
        let negated = f.confidence == Confidence::Unsure || groups.iter().flatten().flatten().any(|w| NEGATIONS.contains(&w.as_str()));
        let mapped = self.matched(f, sentence);
        let allowed = self.allowed.for_frame(f);
        let mut seen = HashSet::new();
        for w in &words {
            if !w.chars().any(char::is_alphanumeric) || w.starts_with('{') || !seen.insert(w.clone()) {
                continue;
            }
            if HEDGES.contains(&w.as_str()) && !hedged && !own.contains(w) {
                v.reasons.push(format!("hedge added: {w}"));
                continue;
            }
            if NEGATIONS.contains(&w.as_str()) && !negated && !own.contains(w) {
                v.reasons.push(format!("negation added: {w}"));
                continue;
            }
            if own.contains(w) || allowed.contains(w.as_str()) || mapped.contains(w) {
                continue;
            }
            if w.chars().any(|c| c.is_ascii_digit()) {
                v.reasons.push(format!("new number: {w}"));
                continue;
            }
            let bare = w.trim_end_matches("'s");
            if is_stopword(bare) || lemma_candidates(bare).iter().any(|l| own.contains(l) || allowed.contains(l.as_str())) {
                continue;
            }
            v.reasons.push(format!("new word: {w}"));
        }
        // the repo admin (2026-12-21): the stiff "Yes, it is: …" form is gone from the phrasings.
        let low = sentence.to_lowercase();
        if ["yes, it is:", "yes, they are:"].iter().any(|p| low.starts_with(p)) {
            v.reasons.push("old yes form: yes, it is:".into());
        }
        // the repo admin (2026-12-22): phrases, not words. A name only whole, in a known fact span; no
        // fragment, nothing said twice.
        let r = crate::spans::read(f, sentence);
        v.reasons.extend(r.reasons);
        if let Some(sp) = &self.spans {
            v.reasons.extend(sp.unknown(f, &r.skeleton).into_iter().map(|p| format!("unknown span: {p}")));
        }
        if let Some((lists, allow)) = &self.content {
            let frame_text: String = f.concepts().iter().map(|c| f.say(c)).collect::<Vec<_>>().join(" | ");
            let in_frame = lists.hits(&frame_text);
            for h in lists.hits(sentence) {
                if matches!(h.level, content::Level::Profanity | content::Level::AdultFactual) && (!allow.allows(h.level) || !in_frame.contains(&h)) {
                    v.reasons.push(format!("content not allowed: {} ({})", h.phrase, h.level.name()));
                }
            }
        }
        if let Some(g) = &self.grammar {
            v.flags = flags(g, f, sentence, &words);
        }
        v
    }

    /// Sentence words the matcher maps to one of the frame's concepts.
    fn matched(&mut self, f: &Frame, sentence: &str) -> HashSet<String> {
        let Some(m) = self.memory.as_mut() else { return HashSet::new() };
        let mut ids: HashSet<u64> = HashSet::new();
        for c in f.concepts() {
            ids.extend(m.exact(c));
            ids.extend(match_paragraph(m, c).matches.iter().map(|x| x.concept));
        }
        match_paragraph(m, sentence).matches.into_iter().filter(|x| ids.contains(&x.concept)).flat_map(|x| x.surface.split(' ').map(str::to_string).collect::<Vec<_>>()).collect()
    }
}

/// The grammar flags: an article before a frame name that takes none (a mass noun such as
/// "a meltwater", a name such as "a France", a plural) or the wrong one ("an kids"), and a
/// capital on a common word ("Chlorine").
fn flags(g: &Grammar, f: &Frame, sentence: &str, words: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    let names: Vec<(String, Vec<String>)> = f.concepts().into_iter().map(|c| (c.to_lowercase(), tokens(f.say(c)))).filter(|(_, t)| !t.is_empty()).collect();
    for (i, w) in words.iter().enumerate() {
        if !matches!(w.as_str(), "a" | "an") {
            continue;
        }
        // Only frame names are judged: the longest one starting right after the article.
        let rest = &words[i + 1..];
        let Some((name, t)) = names.iter().filter(|(_, t)| rest.starts_with(t)).max_by_key(|(_, t)| t.len()) else { continue };
        // Short names only: in "a commune in southeastern France" the usage evidence for the
        // last word says nothing about the article.
        if t.len() > 3 || t.iter().any(|x| PREPOSITIONS.contains(&x.as_str())) {
            continue;
        }
        let head = t.last().map_or("", String::as_str);
        // A compound of two words whose second is a mass noun: "melt" + "water".
        let tail_mass = (3..head.len().saturating_sub(4)).filter(|&k| head.is_char_boundary(k)).any(|k| g.is_word(&head[..k]) && g.is_word(&head[k..]) && g.mass_evidence(&head[k..]) == Some(true));
        let shown = t.join(" ");
        // The data's name table decides kinds when loaded, as the network saw them.
        let kind = g.kinds.as_ref().map(|t| t.kind(name));
        let proper = kind.map_or_else(|| g.is_proper(name), |k| k == Some(crate::names::PROPER));
        let mass = kind.map_or_else(|| g.is_mass(name) || (g.mass_evidence(head).is_none() && tail_mass), |k| k == Some(crate::names::MASS));
        if proper {
            out.push(format!("a/an before a name: {w} {shown}"));
        } else if g.is_plural(name) {
            out.push(format!("a/an before a plural: {w} {shown}"));
        } else if mass {
            out.push(format!("a/an before a mass noun: {w} {shown}"));
        } else if g.a_or_an(&shown) != w {
            out.push(format!("wrong a/an: {w} {shown}"));
        }
    }
    let spelled: HashSet<&str> = f.concepts().into_iter().flat_map(|c| c.split(' ')).collect();
    let raws: Vec<&str> = sentence.split_whitespace().collect();
    let bare = |r: &str| r.trim_matches(|c: char| !c.is_alphanumeric()).to_string();
    let capital = |w: &str| w.chars().next().is_some_and(char::is_uppercase);
    for (i, raw) in raws.iter().enumerate() {
        let word = bare(raw);
        let low = word.to_lowercase();
        // Skipped: a sentence start (also after a colon), "I", acronyms ("TV"), words of a
        // capitalised name ("New York", "United States"), the frame's own spelling, and
        // words writers capitalise ("China", "English").
        let start = i == 0 || raws[i - 1].ends_with(['.', '?', '!', ':']);
        let in_name = (i > 0 && !start && capital(&bare(raws[i - 1]))) || raws.get(i + 1).is_some_and(|n| capital(&bare(n)));
        let acronym = word.chars().filter(|c| c.is_alphabetic()).all(char::is_uppercase);
        if start || word == low || word == "I" || acronym || in_name || spelled.contains(word.as_str()) {
            continue;
        }
        if g.is_word(&low) && !g.is_proper(&low) && g.shown(&low) == low {
            out.push(format!("capital on a common word: {word}"));
        }
    }
    out
}

/// Whether the sentence keeps every required word (for decoding).
pub fn complete(words: &[String], groups: &[crate::required::Group]) -> bool {
    groups.iter().all(|g| g.iter().any(|alt| has(words, alt)))
}
