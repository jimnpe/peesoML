//! Phrase-level faithfulness (repo admin, 2026-12-22): a sentence is read as a *skeleton* — each
//! frame name it says, whole, becomes its role (S subject, Y the asked property, P parent,
//! O object, V the concept in between, C a credit marker), articles go, lists collapse
//! ("O, O and O" → "O") — so a name can only be said whole, and only in a fact span
//! (subject, relation, object) the phrasings or the training sentences use for that kind of
//! frame. Also rejected: a sentence with no main verb (a fragment) and anything said twice.

use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::Path;

use wonder::encode::tokens::is_stopword;

use crate::Frame;
use crate::nn::vocab::tokens;
use crate::required::plural;

/// A fact span must be seen at least this often in training to be trusted (fixed beforehand).
pub const MIN_SEEN: u32 = 3;

const ROLES: [&str; 8] = ["S", "Y", "P", "O", "S+", "Y+", "P+", "O+"];

/// Finite verbs of the phrasings and of common English answers: a sentence needs one.
const VERBS: [&str; 88] = [
    "is", "are", "isn't", "aren't", "was", "were", "am", "be", "can", "can't", "could", "has", "have", "does",
    "do", "don't", "will", "would", "might", "may", "need", "needs", "requires", "require", "use", "uses", "find", "stop",
    "stops", "goes", "go", "cause", "causes", "come", "comes", "bring", "brings", "lead", "leads", "depend", "depends", "means",
    "tend", "tends", "know", "says", "found", "look", "tell", "applies", "apply", "read", "here's", "you'll", "i've", "i'm",
    "get", "gets", "make", "makes", "help", "helps", "work", "works", "happen", "happens", "say", "feel", "feels", "contain",
    "contains", "include", "includes", "belong", "belongs", "live", "lives", "want", "wants", "like", "likes", "seem", "seems", "become",
    "becomes", "mean", "made", "going",
];

fn is_verb(w: &str) -> bool {
    VERBS.contains(&w) || w.ends_with("'s") || w.ends_with("'re") || w == "that's" || w == "it's"
}

/// The kind of frame a skeleton belongs to.
pub fn key(f: &Frame) -> String {
    let rel = format!("{}{}", f.relation.as_deref().unwrap_or("-"), if f.incoming { "^-1" } else { "" });
    let yes = f.yes.map_or("", |y| if y { "yes" } else { "no" });
    format!("{:?}|{rel}|{:?}|{yes}|{}", f.question, f.confidence, if f.maybe { "maybe" } else { "" }).to_lowercase()
}

/// The frame's names, as token sequences (with the plural of the last word), and their role.
fn names(f: &Frame) -> Vec<(Vec<String>, &'static str)> {
    let mut out: Vec<(Vec<String>, &'static str)> = Vec::new();
    let mut add = |name: &str, role: &'static str| {
        let t = tokens(f.say(name));
        if t.is_empty() {
            return;
        }
        let mut pl = t.clone();
        if let Some(last) = pl.last_mut() {
            *last = plural(last);
        }
        // The plural is its own role ("O+"), so "are both cookies" and "are both cookie" differ.
        let plural_role = match role {
            "S" => "S+",
            "Y" => "Y+",
            "P" => "P+",
            "O" => "O+",
            _ => "V+",
        };
        if pl != t {
            out.push((pl, plural_role));
        }
        out.push((t, role));
    };
    if let Some(s) = &f.subject {
        add(&s.name, "S");
    }
    if let Some(o) = &f.other {
        add(&o.name, "Y");
    }
    if let Some(p) = &f.parent {
        add(p, "P");
    }
    for o in &f.objects {
        add(&o.name, "O");
        if let Some(v) = &o.via {
            add(v, "V");
        }
    }
    for o in &f.options {
        add(o, "O");
    }
    // Longest first, so "ice hockey forward" wins over "ice".
    out.sort_by_key(|(t, _)| std::cmp::Reverse(t.len()));
    out
}

/// How often the frame holds the name `t` (as any concept, in the singular or plural).
fn times(f: &Frame, t: &[String]) -> u32 {
    let all = f.concepts();
    let n = all.iter().filter(|c| {
        let c = tokens(f.say(c));
        c == t || c.split_last().zip(t.split_last()).is_some_and(|((cl, cr), (tl, tr))| cr == tr && plural(cl) == *tl)
    });
    u32::try_from(n.count()).unwrap_or(u32::MAX).max(1)
}

/// The pieces of a skeleton that each have to be a known span: its sentences, with the
/// credit markers between them taken out.
pub fn pieces(skeleton: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur: Vec<&str> = Vec::new();
    for w in skeleton.split(' ') {
        if w != "C" {
            cur.push(w);
        }
        if matches!(w, "." | "?" | "!" | "C") && !cur.is_empty() {
            out.push(cur.join(" "));
            cur.clear();
        }
    }
    if !cur.is_empty() {
        out.push(cur.join(" "));
    }
    out
}

pub struct Read {
    pub skeleton: String,
    pub reasons: Vec<String>,
}

/// Reads `sentence` against the frame: its skeleton, and why it fails the phrase rules.
pub fn read(f: &Frame, sentence: &str) -> Read {
    let words = tokens(sentence);
    let names = names(f);
    let name_words: std::collections::HashSet<&str> = names.iter().flat_map(|(t, _)| t.iter().map(String::as_str)).collect();
    let (mut skel, mut reasons): (Vec<String>, Vec<String>) = (Vec::new(), Vec::new());
    let mut said: HashMap<Vec<String>, u32> = HashMap::new();
    let mut clause_verb = false;
    let mut clauses: Vec<String> = Vec::new();
    // A clause as roles (for the verb rule) and as its own words (for the repeat rule).
    let mut clause: Vec<String> = Vec::new();
    let mut raw: Vec<String> = Vec::new();
    let mut i = 0;
    let end_clause = |clause: &mut Vec<String>, raw: &mut Vec<String>, verb: &mut bool, clauses: &mut Vec<String>, reasons: &mut Vec<String>| {
        if !clause.is_empty() {
            if !*verb && clause.iter().any(|w| ROLES.contains(&w.as_str())) {
                reasons.push(format!("fragment: no main verb in \"{}\"", clause.join(" ")));
            }
            let c = raw.join(" ");
            if raw.len() > 2 && clauses.contains(&c) {
                reasons.push(format!("repeated clause: {c}"));
            }
            clauses.push(c);
        }
        clause.clear();
        raw.clear();
        *verb = false;
    };
    while i < words.len() {
        let w = words[i].as_str();
        if let Some((t, role)) = names.iter().find(|(t, _)| words[i..].starts_with(t)) {
            let base: Vec<String> = t.clone();
            let n = said.entry(base.clone()).or_default();
            *n += 1;
            // The subject may open each sentence of a why chain; anything else is said as
            // often as the frame has it (a direct dependent can also be the "through" one).
            if *n > times(f, &base) && !role.starts_with('S') {
                reasons.push(format!("repeated: {}", t.join(" ")));
            }
            raw.extend(t.iter().cloned());
            // "People eat because of hunger": the subject of a goal is itself an action.
            clause_verb |= *role == "S" && f.relation.as_deref() == Some("MotivatedByGoal");
            if skel.last().map(String::as_str) != Some(role) || role.starts_with('S') {
                skel.push(role.to_string());
                clause.push(role.to_string());
            }
            i += t.len();
            continue;
        }
        // A credit marker, or the credit text put in its place ("[read: …]").
        if w.starts_with("{credit") || w == "[" {
            skel.push("C".into());
            if w == "[" {
                i += words[i..].iter().position(|x| x == "]").unwrap_or(words.len() - i);
            }
            i += 1;
            continue;
        }
        if matches!(w, "." | "?" | "!" | ";") {
            end_clause(&mut clause, &mut raw, &mut clause_verb, &mut clauses, &mut reasons);
            skel.push(w.to_string());
            i += 1;
            continue;
        }
        if !w.chars().any(char::is_alphanumeric) || matches!(w, "a" | "an" | "the") {
            i += 1;
            continue;
        }
        // A word of a frame name, said without the rest of the name.
        if name_words.contains(w) && !is_stopword(w) {
            reasons.push(format!("partial name: {w}"));
        }
        // "O and O", "O, O or O": one list.
        let list_word = matches!(w, "and" | "or") && skel.last().is_some_and(|r| r.starts_with('O')) && names.iter().any(|(t, r)| r.starts_with('O') && words[i + 1..].starts_with(t));
        if !list_word {
            clause_verb |= is_verb(w);
            skel.push(w.to_string());
            clause.push(w.to_string());
            raw.push(w.to_string());
        }
        i += 1;
    }
    end_clause(&mut clause, &mut raw, &mut clause_verb, &mut clauses, &mut reasons);
    reasons.dedup();
    Read { skeleton: skel.join(" "), reasons }
}

/// Fact spans seen in training, per kind of frame (`spans.tsv`: key, skeleton, count).
#[derive(Clone, Debug, Default)]
pub struct Spans(HashMap<String, HashMap<String, u32>>);

impl Spans {
    pub fn add(&mut self, f: &Frame, sentence: &str) {
        let r = read(f, sentence);
        if r.reasons.is_empty() {
            let m = self.0.entry(key(f)).or_default();
            for p in pieces(&r.skeleton) {
                *m.entry(p).or_default() += 1;
            }
        }
    }

    /// The pieces of `skeleton` not seen often enough in training for this kind of frame.
    pub fn unknown(&self, f: &Frame, skeleton: &str) -> Vec<String> {
        let m = self.0.get(&key(f));
        pieces(skeleton).into_iter().filter(|p| !m.and_then(|m| m.get(p)).is_some_and(|n| *n >= MIN_SEEN)).collect()
    }

    pub fn to_tsv(&self) -> String {
        let mut rows: Vec<String> = self.0.iter().flat_map(|(k, m)| m.iter().filter(|(_, n)| **n >= MIN_SEEN).map(move |(s, n)| format!("{k}\t{s}\t{n}\n"))).collect();
        rows.sort();
        rows.concat()
    }

    pub fn load(path: &Path) -> io::Result<Self> {
        let mut s = Self::default();
        for l in fs::read_to_string(path)?.lines() {
            let f: Vec<&str> = l.split('\t').collect();
            if let [k, sk, n] = f[..] {
                s.0.entry(k.to_string()).or_default().insert(sk.to_string(), n.parse().unwrap_or(0));
            }
        }
        Ok(s)
    }
}
