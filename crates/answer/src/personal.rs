//! Personal memory as structured records. "Remember that …" stores a record with a subject, a
//! relation, a slot (when, where, who, what), the value, the original sentence, the date and
//! the source ("told by user") in `<personal>.records`, and the record's key vector (bundle of
//! its subject and relation words) as a plastic bridge in `personal.hdc`. Recall matches the
//! question's words against the record's parts (subject and relation, and the slot asked
//! for), not sentence similarity.
//!
//! Every change is logged in `<personal>.audit.log` (date, action, record id; never the
//! content). Deleting removes the record line, its bridge in `personal.hdc` and any old
//! sentence text, so nothing of it is left. Sentences remembered before records existed
//! (`personal.hdc.lang`) are migrated on open, marked as migrated with an unknown date.

use std::fs::{self, File, OpenOptions};
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};

use codec_lang::LangRulePack;
use hdc_math::HyperVector10k;
use snn_kernel::SnnKernel;
use storage_mmap::HdcMmap;
use wonder::encode::lemma::irregular;

pub use crate::parse::{second_person, today};
use crate::parse::{Slot, parse, question_slot};

const TAG: &str = "[Remembered] ";
pub const TOLD: &str = "told by user";
const STOPWORDS: [&str; 44] = [
    "a", "an", "the", "my", "your", "our", "i", "me", "you", "we", "it", "is", "are", "was", "were", "be", "do",
    "does", "did", "when", "what", "where", "who", "how", "why", "which", "that", "this", "on", "in", "at", "of",
    "to", "for", "and", "or", "remember", "please", "tell", "can", "could", "will", "would", "again",
];

/// Content words in dictionary form ("runs" → "run", "nights" → "night").
pub fn content_words(text: &str) -> Vec<String> {
    text.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty() && !STOPWORDS.contains(w))
        .map(|w| {
            if let Some(l) = irregular(w) {
                l.to_string()
            } else if w.len() > 3 && w.ends_with('s') && !w.ends_with("ss") && !w.ends_with("us") {
                w[..w.len() - 1].to_string()
            } else {
                w.to_string()
            }
        })
        .collect()
}

/// Bundle of the words' label vectors (`None` without content words).
pub fn key_vector(text: &str) -> Option<HyperVector10k> {
    let v: Vec<HyperVector10k> = content_words(text).iter().map(|w| HyperVector10k::from_label(&format!("word:{w}"))).collect();
    (!v.is_empty()).then(|| HyperVector10k::bundle(&v))
}

#[derive(Clone, Debug, PartialEq)]
pub struct Record {
    pub id: u32,
    pub date: String,
    pub source: String,
    pub subject: String,
    pub relation: String,
    pub slot: Slot,
    pub value: String,
    pub sentence: String,
}

impl Record {
    /// The bridge target in `personal.hdc` (stable per record id).
    fn concept(&self) -> u64 {
        HyperVector10k::from_label(&format!("record:{}", self.id)).0[0]
    }

    fn key_text(&self) -> String {
        format!("{} {}", self.subject, self.relation)
    }

    fn line(&self) -> String {
        let clean = |s: &str| s.replace(['\t', '\n', '\r'], " ");
        [self.id.to_string(), clean(&self.date), clean(&self.source), clean(&self.subject), clean(&self.relation), self.slot.to_string(), clean(&self.value), clean(&self.sentence)].join("\t")
    }

    fn from_line(line: &str) -> Option<Self> {
        let c: Vec<&str> = line.split('\t').collect();
        if c.len() != 8 {
            return None;
        }
        Some(Self {
            id: c[0].parse().ok()?,
            date: c[1].into(),
            source: c[2].into(),
            subject: c[3].into(),
            relation: c[4].into(),
            slot: Slot::parse(c[5])?,
            value: c[6].into(),
            sentence: c[7].into(),
        })
    }

    /// Share of the record's subject-and-relation words the question names, if the slot fits.
    pub fn score(&self, question: &str) -> f32 {
        // "what" asks about anything; when, where and who must fit the record's slot.
        if let Some(s) = question_slot(question)
            && s != Slot::What
            && s != self.slot
        {
            return 0.0;
        }
        let key = content_words(&self.key_text());
        let q = content_words(question);
        key.iter().filter(|k| q.contains(k)).count() as f32 / key.len().max(1) as f32
    }
}

pub struct Personal {
    path: PathBuf,
    kernel: SnnKernel,
    pub records: Vec<Record>,
}

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    PathBuf::from(format!("{}{suffix}", path.display()))
}

impl Personal {
    pub fn open(path: &Path) -> io::Result<Self> {
        let mut kernel = SnnKernel::new(false);
        if path.exists() {
            kernel.load_personal_hdc(&HdcMmap::open(path)?);
        }
        let text = fs::read_to_string(with_suffix(path, ".records")).unwrap_or_default();
        let records = text.lines().filter(|l| !l.starts_with('#')).filter_map(Record::from_line).collect();
        let mut p = Self { path: path.to_path_buf(), kernel, records };
        p.migrate()?;
        Ok(p)
    }

    /// Moves sentences from the old `personal.hdc.lang` format into records.
    fn migrate(&mut self) -> io::Result<()> {
        let lang = with_suffix(&self.path, ".lang");
        if !lang.exists() {
            return Ok(());
        }
        let pack = LangRulePack::from_file(&lang)?;
        let old: Vec<(u64, String)> =
            pack.realizations.iter().filter_map(|r| r.snippet.strip_prefix(TAG).map(|s| (r.concept_id, s.to_string()))).collect();
        if old.is_empty() {
            return Ok(());
        }
        for (concept, sentence) in old {
            self.kernel.warm.bridges.retain(|b| b.target_concept != concept);
            let id = self.add(&sentence, "unknown", &format!("{TOLD} (migrated from personal.hdc)"))?;
            self.log("migrate", id)?;
        }
        fs::remove_file(&lang)?;
        self.save()
    }

    fn next_id(&self) -> u32 {
        self.records.iter().map(|r| r.id).max().unwrap_or(0) + 1
    }

    fn add(&mut self, sentence: &str, date: &str, source: &str) -> io::Result<u32> {
        let p = parse(sentence);
        let r = Record { id: self.next_id(), date: date.into(), source: source.into(), subject: p.subject, relation: p.relation, slot: p.slot, value: p.value, sentence: sentence.into() };
        if let Some(key) = key_vector(&r.key_text()).or_else(|| key_vector(sentence)) {
            self.kernel.reward_ltp(key, r.concept());
        }
        let id = r.id;
        self.records.push(r);
        Ok(id)
    }

    /// Stores `sentence`; returns it in second person for the reply.
    pub fn remember(&mut self, sentence: &str) -> io::Result<String> {
        if content_words(sentence).is_empty() {
            return Err(io::Error::other("nothing to remember"));
        }
        let id = self.add(sentence, &today(), TOLD)?;
        self.log("remember", id)?;
        self.save()?;
        Ok(second_person(sentence))
    }

    /// The best-matching record and its score.
    pub fn best(&self, question: &str) -> Option<(&Record, f32)> {
        self.records.iter().map(|r| (r, r.score(question))).filter(|x| x.1 > 0.0).max_by(|a, b| a.1.total_cmp(&b.1).then(b.0.id.cmp(&a.0.id)))
    }

    pub fn get(&self, id: u32) -> Option<&Record> {
        self.records.iter().find(|r| r.id == id)
    }

    /// Records whose fields contain every word of `text` (case ignored).
    pub fn search(&self, text: &str) -> Vec<&Record> {
        let words: Vec<String> = text.to_lowercase().split_whitespace().map(str::to_string).collect();
        self.records.iter().filter(|r| words.iter().all(|w| r.line().to_lowercase().contains(w.as_str()))).collect()
    }

    /// Changes one field (`subject`, `relation`, `slot`, `value`, `sentence`); notes the edit
    /// in the source.
    pub fn edit(&mut self, id: u32, field: &str, value: &str) -> io::Result<()> {
        let bad = |m: String| io::Error::new(io::ErrorKind::InvalidInput, m);
        let concept = self.get(id).ok_or_else(|| bad(format!("no record {id}")))?.concept();
        let r = self.records.iter_mut().find(|r| r.id == id).expect("found above");
        // The sentence is what recall says back, so a changed part changes it too.
        let old = match field {
            "subject" => r.subject.clone(),
            "relation" => r.relation.clone(),
            "value" => r.value.clone(),
            _ => String::new(),
        };
        if !old.is_empty()
            && let Some(at) = r.sentence.to_lowercase().find(&old.to_lowercase())
        {
            r.sentence.replace_range(at..at + old.len(), value);
        }
        match field {
            "subject" => r.subject = value.to_lowercase(),
            "relation" => r.relation = value.to_lowercase(),
            "slot" => r.slot = Slot::parse(value).ok_or_else(|| bad(format!("slot must be when, where, who or what, not {value}")))?,
            "value" => r.value = value.into(),
            "sentence" => r.sentence = value.into(),
            other => return Err(bad(format!("unknown field {other} (subject, relation, slot, value, sentence)"))),
        }
        let note = format!("; edited by user {}", today());
        if !r.source.ends_with(&note) {
            r.source.push_str(&note);
        }
        let key = key_vector(&r.key_text());
        self.kernel.warm.bridges.retain(|b| b.target_concept != concept);
        if let Some(key) = key {
            self.kernel.reward_ltp(key, concept);
        }
        self.log(&format!("edit {field}"), id)?;
        self.save()
    }

    /// Removes the record and its bridge for good; returns it (for the reply only).
    pub fn delete(&mut self, id: u32, how: &str) -> io::Result<Record> {
        let at = self.records.iter().position(|r| r.id == id).ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, format!("no record {id}")))?;
        let r = self.records.remove(at);
        self.kernel.warm.bridges.retain(|b| b.target_concept != r.concept());
        self.log(how, id)?;
        self.save()?;
        Ok(r)
    }

    /// Where a record came from, as shown to the user.
    pub fn origin(r: &Record) -> String {
        let when = if r.date == "unknown" { "date unknown".to_string() } else { format!("on {}", r.date) };
        format!("{}, {when} (record {})", r.source, r.id)
    }

    pub fn count(&self) -> usize {
        self.records.len()
    }

    fn log(&self, action: &str, id: u32) -> io::Result<()> {
        let mut f = OpenOptions::new().create(true).append(true).open(with_suffix(&self.path, ".audit.log"))?;
        writeln!(f, "{}\t{action}\trecord {id}", today())
    }

    fn save(&self) -> io::Result<()> {
        let tmp = with_suffix(&self.path, ".records.tmp");
        let mut out = BufWriter::new(File::create(&tmp)?);
        writeln!(out, "# id\tdate\tsource\tsubject\trelation\tslot\tvalue\tsentence")?;
        for r in &self.records {
            writeln!(out, "{}", r.line())?;
        }
        out.flush()?;
        drop(out);
        fs::rename(tmp, with_suffix(&self.path, ".records"))?;
        self.kernel.save_personal_hdc(&self.path)
    }
}
