//! Personal memory as structured records. "Remember that …" stores a record with a subject, a
//! relation, a slot (when, where, who, what), the value, the original sentence, the date and
//! the source ("told by user") in `<personal>.records`, and the record's key vector (bundle of
//! its subject and relation words) in `personal.hdc`, a plain HDC image rewritten from the
//! records on every change (no SNN tiers: 2026-12-19 decision). Recall matches the
//! question's words against the record's parts (subject and relation, and the slot asked
//! for), not sentence similarity.
//!
//! Every change is logged in `<personal>.audit.log` (date, action, record id; never the
//! content). Deleting removes the record line, its bridge in `personal.hdc` and any old
//! sentence text, so nothing of it is left. Sentences remembered before records existed
//! (`personal.hdc.lang`) are migrated on open, marked as migrated with an unknown date.

use fs_err::{self as fs, File, OpenOptions};
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};

use codec_lang::LangRulePack;
use hdc_math::HyperVector10k;
use storage_mmap::{NodeFlags, NodeMeta, RESTING_SALIENCE_Q16, SUPERBLOCK_FLAG_PERSONAL_OVERLAY, SynapseEdge, write_hdc_file_with_flags};
use wonder::encode::lemma::irregular;

pub use crate::parse::{second_person, today};
use crate::parse::{Slot, parse, question_slot};

const TAG: &str = "[Remembered] ";
pub const TOLD: &str = "told by user";
/// Edge weight scale of the personal overlay layout (as `snn-kernel` reads it, for `run`).
const WEIGHT_SCALE: f32 = 8_192.0;
const KEY_WEIGHT: f32 = 0.5;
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
        if question_slot(question).is_some_and(|s| s != Slot::What && s != self.slot) {
            return 0.0;
        }
        let key = content_words(&self.key_text());
        let q = content_words(question);
        // "Called" alone is no question about "my sister", nor is "Katniss Everdeen's sister":
        // the subject has to be in it, and not as somebody else's.
        let (subject, typed) = (content_words(&self.subject), question.to_lowercase().replace('’', "'"));
        let short = ["what's", "who's", "where's", "when's", "how's", "it's", "that's", "there's", "he's", "she's", "here's"];
        let mine = typed.split(|c: char| !c.is_alphanumeric()).any(|w| ["my", "our", "i", "me", "mine", "ours"].contains(&w));
        let others = !mine && typed.split(|c: char| !c.is_alphanumeric() && c != '\'').any(|w| w.ends_with("'s") && !short.contains(&w) && !subject.contains(&w[..w.len() - 2].to_string()));
        let off = !subject.is_empty() && !subject.iter().any(|k| q.contains(k)) || others;
        if off { 0.0 } else { key.iter().filter(|k| q.contains(k)).count() as f32 / key.len().max(1) as f32 }
    }
}

pub struct Personal {
    path: PathBuf,
    pub records: Vec<Record>,
    /// Ids remembered since this was opened.
    pub(crate) session: Vec<u32>,
}

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    PathBuf::from(format!("{}{suffix}", path.display()))
}

impl Personal {
    pub fn open(path: &Path) -> io::Result<Self> {
        let text = fs::read_to_string(with_suffix(path, ".records")).unwrap_or_default();
        let records = text.lines().filter(|l| !l.starts_with('#')).filter_map(Record::from_line).collect();
        let mut p = Self { path: path.to_path_buf(), records, session: Vec::new() };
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
        let _leave = maintenance::writing()?;
        let old: Vec<(u64, String)> =
            pack.realizations.iter().filter_map(|r| r.snippet.strip_prefix(TAG).map(|s| (r.concept_id, s.to_string()))).collect();
        if old.is_empty() {
            return Ok(());
        }
        for (_, sentence) in old {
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
        let id = r.id;
        self.records.push(r);
        Ok(id)
    }

    /// Stores `sentence`; returns it in second person for the reply.
    pub fn remember(&mut self, sentence: &str) -> io::Result<String> {
        if content_words(sentence).is_empty() {
            return Err(io::Error::other("nothing to remember"));
        }
        let _leave = maintenance::writing()?;
        let id = self.add(sentence, &today(), TOLD)?;
        self.session.push(id);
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
        let _leave = maintenance::writing()?;
        let bad = |m: String| io::Error::new(io::ErrorKind::InvalidInput, m);
        self.get(id).ok_or_else(|| bad(format!("no record {id}")))?;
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
        self.log(&format!("edit {field}"), id)?;
        self.save()
    }

    /// Removes the record and its bridge for good; returns it (for the reply only).
    pub fn delete(&mut self, id: u32, how: &str) -> io::Result<Record> {
        let _leave = maintenance::writing()?;
        let at = self.records.iter().position(|r| r.id == id).ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, format!("no record {id}")))?;
        let r = self.records.remove(at);
        self.session.retain(|s| *s != id);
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
        self.save_image()
    }

    /// Writes each record's key vector to `personal.hdc` (one node per record, in the
    /// personal-overlay layout, so the legacy `run` REPL can still read it).
    fn save_image(&self) -> io::Result<()> {
        let keyed: Vec<(&Record, HyperVector10k)> =
            self.records.iter().filter_map(|r| key_vector(&r.key_text()).or_else(|| key_vector(&r.sentence)).map(|k| (r, k))).collect();
        let vectors: Vec<HyperVector10k> = keyed.iter().map(|x| x.1).collect();
        let metas: Vec<NodeMeta> = keyed.iter().enumerate().map(|(i, (r, _))| NodeMeta {
            concept_id: r.concept(),
            edge_start: i as u32,
            edge_len: 1,
            flags: NodeFlags::PlasticPersonal as u16,
            base_potential: KEY_WEIGHT,
            base_salience_q16: RESTING_SALIENCE_Q16,
            plasticity_flags: 1,
            tag: 0,
            last_spike_tick: u64::from(r.id),
        }).collect();
        let edges: Vec<SynapseEdge> = keyed.iter().map(|(r, _)| SynapseEdge {
            target_idx: r.concept() as u32,
            weight_q15: (KEY_WEIGHT * WEIGHT_SCALE).round() as i16,
            delay_ticks: 1,
            plasticity_flags: 1,
        }).collect();
        write_hdc_file_with_flags(&self.path, SUPERBLOCK_FLAG_PERSONAL_OVERLAY, &vectors, &metas, &edges)
    }
}
