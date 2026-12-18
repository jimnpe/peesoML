//! Personal memory: "remember that ..." is written to `personal.hdc` as a plastic bridge from
//! the sentence's key vector (bundle of its content words) to a new personal concept, with the
//! sentence itself in `personal.hdc.lang` (`realize <id> [text] => "[Remembered] ..."`), the
//! file `/teach` already uses. Recall bundles the question's content words the same way and
//! takes the most similar remembered key above the recall threshold. A new session reads both
//! files back, so what was remembered survives restarts. Deleting the two files forgets it all.

use std::fs::File;
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};

use codec_lang::{LangRulePack, RealizeRule};
use hdc_math::HyperVector10k;
use snn_kernel::SnnKernel;
use storage_mmap::HdcMmap;
use wonder::encode::lemma::irregular;

const TAG: &str = "[Remembered] ";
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

/// Bundle of the content words' label vectors (`None` without content words).
pub fn key_vector(text: &str) -> Option<HyperVector10k> {
    let v: Vec<HyperVector10k> = content_words(text).iter().map(|w| HyperVector10k::from_label(&format!("word:{w}"))).collect();
    (!v.is_empty()).then(|| HyperVector10k::bundle(&v))
}

/// "my backup runs" → "your backup runs": the sentence as said back to the user.
pub fn second_person(text: &str) -> String {
    text.split(' ')
        .map(|w| match w.to_lowercase().as_str() {
            "my" => "your".to_string(),
            "mine" => "yours".to_string(),
            "i" => "you".to_string(),
            "me" => "you".to_string(),
            "i'm" => "you're".to_string(),
            "am" => "are".to_string(),
            _ => w.to_string(),
        })
        .collect::<Vec<_>>()
        .join(" ")
}

pub struct Personal {
    path: PathBuf,
    kernel: SnnKernel,
    pack: LangRulePack,
}

fn lang_path(path: &Path) -> PathBuf {
    PathBuf::from(format!("{}.lang", path.display()))
}

impl Personal {
    pub fn open(path: &Path) -> io::Result<Self> {
        let mut kernel = SnnKernel::new(false);
        if path.exists() {
            kernel.load_personal_hdc(&HdcMmap::open(path)?);
        }
        let lp = lang_path(path);
        let pack = if lp.exists() { LangRulePack::from_file(&lp)? } else { LangRulePack { lang: "en".into(), ..Default::default() } };
        Ok(Self { path: path.to_path_buf(), kernel, pack })
    }

    /// Stores `sentence`; returns it in second person for the reply.
    pub fn remember(&mut self, sentence: &str) -> io::Result<String> {
        let key = key_vector(sentence).ok_or_else(|| io::Error::other("nothing to remember"))?;
        let id = HyperVector10k::from_label(&format!("remembered:{}", sentence.to_lowercase())).0[0];
        self.kernel.reward_ltp(key, id);
        self.pack.realizations.retain(|r| r.concept_id != id);
        self.pack.realizations.push(RealizeRule { concept_id: id, target_lang: "text".into(), snippet: format!("{TAG}{sentence}") });
        self.kernel.save_personal_hdc(&self.path)?;
        self.save_lang()?;
        Ok(second_person(sentence))
    }

    fn save_lang(&self) -> io::Result<()> {
        let mut out = BufWriter::new(File::create(lang_path(&self.path))?);
        writeln!(out, "lang = \"en\"")?;
        let mut bindings: Vec<(&String, &String)> = self.pack.bindings.iter().collect();
        bindings.sort();
        for (surface, canonical) in bindings {
            writeln!(out, "bind \"{surface}\" -> \"{canonical}\"")?;
        }
        for r in &self.pack.realizations {
            writeln!(out, "realize {} [{}] => \"{}\"", r.concept_id, r.target_lang, r.snippet.replace('"', "'"))?;
        }
        out.flush()
    }

    /// The remembered sentence most similar to `question` and its similarity, if any.
    pub fn best(&self, question: &str) -> Option<(String, f32)> {
        let q = key_vector(question)?;
        self.kernel
            .warm
            .bridges
            .iter()
            .filter_map(|b| {
                let rule = self.pack.realizations.iter().find(|r| r.concept_id == b.target_concept)?;
                let sentence = rule.snippet.strip_prefix(TAG)?;
                Some((sentence.to_string(), q.similarity(&b.query_vector)))
            })
            .max_by(|a, b| a.1.total_cmp(&b.1))
    }

    pub fn count(&self) -> usize {
        self.pack.realizations.iter().filter(|r| r.snippet.starts_with(TAG)).count()
    }
}
