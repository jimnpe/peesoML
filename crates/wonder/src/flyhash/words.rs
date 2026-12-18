//! Part A: FlyHash codes of words from their letter 3-gram counts, for the fuzzy matcher's
//! candidate list. Trigrams are hashed (FNV-1a) into `trigram_inputs` input dimensions.

use std::collections::HashMap;
use std::io;
use std::path::Path;

use codec_lang::extract_trigrams;

use super::config::FlyFile;
use super::index::FlyIndex;
use super::Projection;

fn bucket(gram: &str, dim: usize) -> u32 {
    let mut h = 0xCBF2_9CE4_8422_2325u64;
    for &b in gram.as_bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01B3);
    }
    (h % dim as u64) as u32
}

/// Hashed trigram counts of a word, as sparse input.
pub fn trigram_input(word: &str, dim: usize) -> Vec<(u32, u32)> {
    let mut counts: HashMap<u32, u32> = HashMap::new();
    for g in extract_trigrams(word) {
        *counts.entry(bucket(&g, dim)).or_insert(0) += 1;
    }
    let mut v: Vec<(u32, u32)> = counts.into_iter().collect();
    v.sort_unstable();
    v
}

/// The word projection and the inverted index over a vocabulary (item `i` = word `i`).
pub struct FlyWords {
    pub proj: Projection,
    pub index: FlyIndex,
    pub shortlist: usize,
}

impl FlyWords {
    pub fn build(file: &FlyFile, keys: &[String]) -> Self {
        Self::build_with(Projection::new(file.words, file.word_inputs), keys, file.word_shortlist)
    }

    pub fn build_with(proj: Projection, keys: &[String], shortlist: usize) -> Self {
        let dim = proj.input_dim;
        let index = FlyIndex::build(proj.outputs(), keys.len(), |i| proj.code_sparse(&trigram_input(&keys[i], dim)));
        Self { proj, index, shortlist }
    }

    /// Loads the stored projection and index from `dir` when they were built with this
    /// config over this vocabulary (recorded in `words.flyidx.key`), otherwise builds and
    /// stores them.
    pub fn load_or_build(file: &FlyFile, keys: &[String], dir: &Path) -> io::Result<Self> {
        let proj = Projection::load_or_create(&dir.join("words.flyproj"), file.words, file.word_inputs)?;
        let (index_path, key_path) = (dir.join("words.flyidx"), dir.join("words.flyidx.key"));
        let mut h = 0xCBF2_9CE4_8422_2325u64;
        for k in keys {
            for &b in k.as_bytes().iter().chain(b"\n") {
                h = (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01B3);
            }
        }
        let key = format!("{} trigram_inputs={} words={} vocab_hash={h:016x}\n", file.words.to_line(), file.word_inputs, keys.len());
        if std::fs::read_to_string(&key_path).ok().as_deref() == Some(key.as_str())
            && let Ok(index) = FlyIndex::load(&index_path)
        {
            return Ok(Self { proj, index, shortlist: file.word_shortlist });
        }
        let w = Self::build_with(proj, keys, file.word_shortlist);
        w.index.save(&index_path)?;
        std::fs::write(key_path, key)?;
        Ok(w)
    }

    /// Vocabulary ids sharing the most active units with `word`.
    pub fn candidates(&self, word: &str) -> Vec<u32> {
        let code = self.proj.code_sparse(&trigram_input(word, self.proj.input_dim));
        self.index.candidates(&code, self.shortlist).into_iter().map(|(i, _)| i).collect()
    }
}
