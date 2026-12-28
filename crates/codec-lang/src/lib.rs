mod phrase;
pub mod seed;
pub mod semantic;

use std::collections::HashMap;
use fs_err as fs;
use std::io;
use std::path::Path;

use hdc_math::HyperVector10k;
use snn_kernel::SnnKernel;

pub use phrase::encode_phrase_with_ngrams;

/// Encodes a slice of canonical concept tokens into a bundled 10k-bit hypervector.
pub fn encode_concept_tokens(tokens: &[&str]) -> HyperVector10k {
    let vecs: Vec<HyperVector10k> = tokens
        .iter()
        .map(|token| HyperVector10k::from_label(&token.to_ascii_lowercase()))
        .collect();
    HyperVector10k::bundle(&vecs)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RealizeRule {
    pub concept_id: u64,
    pub target_lang: String,
    pub snippet: String,
}

/// Declarative `.lang` rule pack mapping surface tokens to canonical concept tokens
/// and realizing Hot concepts into target language snippets.
#[derive(Clone, Debug, Default)]
pub struct LangRulePack {
    pub lang: String,
    pub bindings: HashMap<String, String>,
    pub concepts: HashMap<u64, HyperVector10k>,
    pub realizations: Vec<RealizeRule>,
}

fn unquote(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.len() >= 2 && trimmed.starts_with('"') && trimmed.ends_with('"') {
        Ok(trimmed[1..trimmed.len() - 1].to_string())
    } else {
        Err(format!("expected quoted string, got `{trimmed}`"))
    }
}

impl LangRulePack {
    pub fn from_file(path: &Path) -> io::Result<Self> {
        let content = fs::read_to_string(path)?;
        Self::parse(&content).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
    }

    /// Parses a declarative `.lang` rule pack specification.
    pub fn parse(source: &str) -> Result<Self, String> {
        let mut pack = Self::default();

        for (line_idx, raw_line) in source.lines().enumerate() {
            let line = raw_line.trim();
            if line.is_empty() || line.starts_with('#') || line.starts_with("//") {
                continue;
            }
            let line_no = line_idx + 1;

            if let Some(rest) = line.strip_prefix("lang") {
                let rhs = rest.trim_start().strip_prefix('=')
                    .ok_or_else(|| format!("line {line_no}: expected `lang = \"...\"`"))?;
                pack.lang = unquote(rhs)?;
            } else if let Some(rest) = line.strip_prefix("bind") {
                let (lhs, rhs) = rest.split_once("->")
                    .ok_or_else(|| format!("line {line_no}: expected `bind \"a\" -> \"b\"`"))?;
                pack.bindings.insert(unquote(lhs)?.to_ascii_lowercase(), unquote(rhs)?.to_ascii_lowercase());
            } else if let Some(rest) = line.strip_prefix("concept") {
                let (id_part, tokens_part) = rest.split_once('=')
                    .ok_or_else(|| format!("line {line_no}: expected `concept ID = \"...\"`"))?;
                let concept_id: u64 = id_part.trim().parse()
                    .map_err(|_| format!("line {line_no}: invalid concept id `{}`", id_part.trim()))?;
                let token_str = unquote(tokens_part)?;
                let tokens: Vec<&str> = token_str.split_whitespace().collect();
                pack.concepts.insert(concept_id, encode_concept_tokens(&tokens));
            } else if let Some(rest) = line.strip_prefix("realize") {
                let (head, snippet_raw) = rest.split_once("=>")
                    .ok_or_else(|| format!("line {line_no}: expected `realize ID [lang] => \"...\"`"))?;
                let head = head.trim();
                let open = head.find('[').ok_or_else(|| format!("line {line_no}: missing `[target_lang]`"))?;
                let close = head.find(']').ok_or_else(|| format!("line {line_no}: missing `]`"))?;
                if close <= open {
                    return Err(format!("line {line_no}: malformed `[target_lang]`"));
                }
                let concept_id: u64 = head[..open].trim().parse()
                    .map_err(|_| format!("line {line_no}: invalid concept id"))?;
                let target_lang = head[open + 1..close].trim().to_ascii_lowercase();
                pack.realizations.push(RealizeRule { concept_id, target_lang, snippet: unquote(snippet_raw)? });
            } else {
                return Err(format!("line {line_no}: unrecognized directive `{line}`"));
            }
        }
        Ok(pack)
    }

    /// Merges another rule pack's bindings, concepts, and realizations into `self`.
    pub fn merge(&mut self, other: LangRulePack) {
        self.bindings.extend(other.bindings);
        self.concepts.extend(other.concepts);
        self.realizations.extend(other.realizations);
    }

    /// Translates text, AST tokens, or canonical URIs into a `HyperVector10k` with 3-char n-gram fallback.
    pub fn encode_query(&self, text: &str) -> HyperVector10k {
        let trimmed = text.trim();
        let unbracketed = trimmed
            .strip_prefix('<')
            .and_then(|s| s.strip_suffix('>'))
            .unwrap_or(trimmed);
        if !unbracketed.contains(char::is_whitespace)
            && (unbracketed.starts_with("http://")
                || unbracketed.starts_with("https://")
                || unbracketed.starts_with("urn:"))
        {
            return HyperVector10k::from_label(unbracketed);
        }

        let mut lexicon_vecs = Vec::new();
        let mut ngram_vecs = Vec::new();
        for raw_token in text.split(|c: char| !c.is_alphanumeric() && c != '_') {
            if raw_token.is_empty() {
                continue;
            }
            let lower = raw_token.to_ascii_lowercase();
            if let Some(canonical) = self.bindings.get(&lower) {
                lexicon_vecs.push(HyperVector10k::from_label(canonical));
            } else if lower.len() >= 3 && !is_stopword(&lower) {
                if let Some(fuzzy_canon) = self.fuzzy_match_binding(&lower) {
                    lexicon_vecs.push(HyperVector10k::from_label(fuzzy_canon));
                } else {
                    for gram in extract_trigrams(&lower) {
                        ngram_vecs.push(HyperVector10k::from_label(&gram));
                    }
                }
            }
        }
        if !ngram_vecs.is_empty() {
            let subword = HyperVector10k::bundle(&ngram_vecs);
            if lexicon_vecs.is_empty() {
                return subword;
            }
            let mut combined = Vec::with_capacity(lexicon_vecs.len() * 2 + 1);
            for v in &lexicon_vecs {
                combined.push(*v);
                combined.push(*v);
            }
            combined.push(subword);
            return HyperVector10k::bundle(&combined);
        }
        HyperVector10k::bundle(&lexicon_vecs)
    }

    fn fuzzy_match_binding(&self, word: &str) -> Option<&str> {
        if word.len() < 4 {
            return None;
        }
        let word_hv = encode_trigrams(word)?;
        let mut best: Option<(f32, &str)> = None;
        for (key, canonical) in &self.bindings {
            if key.len() < 4 {
                continue;
            }
            if let Some(key_hv) = encode_trigrams(key) {
                let sim = word_hv.similarity(&key_hv);
                if sim >= 0.70 && best.is_none_or(|(b, _)| sim > b) {
                    best = Some((sim, canonical.as_str()));
                }
            }
        }
        best.map(|(_, canon)| canon)
    }

    /// Inspects `kernel.hot` for promoted active concepts and realizes the highest-potential
    /// matching rule for `target_lang`.
    pub fn realize_hot(&self, kernel: &SnnKernel, target_lang: &str) -> Option<String> {
        let target = target_lang.to_ascii_lowercase();
        let mut best: Option<(f32, u64, &str)> = None;
        for (concept_id, potential, spike_tick) in kernel.hot.iter_active() {
            if let Some(rule) = self
                .realizations
                .iter()
                .find(|r| r.concept_id == concept_id && r.target_lang == target)
                && best.is_none_or(|(bp, bt, _)| potential > bp || (potential == bp && spike_tick > bt))
            {
                best = Some((potential, spike_tick, rule.snippet.as_str()));
            }
        }
        best.map(|(_, _, snippet)| snippet.to_string())
    }

    /// Realizes the highest-scoring Hot concept fired on `kernel.current_tick` for `query_hv`.
    pub fn realize_hot_for_query(
        &self,
        kernel: &SnnKernel,
        query_hv: &HyperVector10k,
        target_lang: &str,
    ) -> Option<(u64, f32, String)> {
        self.realize_hot_since(kernel, query_hv, target_lang, kernel.current_tick)
    }

    /// Realizes the highest-scoring Hot concept fired at or after `min_tick` for `query_hv`.
    pub fn realize_hot_since(
        &self,
        kernel: &SnnKernel,
        query_hv: &HyperVector10k,
        target_lang: &str,
        min_tick: u64,
    ) -> Option<(u64, f32, String)> {
        let target = target_lang.to_ascii_lowercase();
        let mut best: Option<(u64, f32, f32, &str)> = None;
        for (concept_id, hot_vec, potential, spike_tick) in kernel.hot.iter_active_with_vectors() {
            if spike_tick < min_tick {
                continue;
            }
            if let Some(rule) = self
                .realizations
                .iter()
                .find(|r| r.concept_id == concept_id && r.target_lang == target)
            {
                let score = potential * query_hv.similarity(hot_vec);
                if best.is_none_or(|(_, _, bs, _)| score > bs) {
                    best = Some((concept_id, potential, score, rule.snippet.as_str()));
                }
            }
        }
        best.map(|(id, pot, _, snippet)| (id, pot, snippet.to_string()))
    }
}

/// Extracts overlapping 3-character n-grams from an alphanumeric token.
pub fn extract_trigrams(word: &str) -> Vec<String> {
    let chars: Vec<char> = word
        .chars()
        .filter(|c| c.is_alphanumeric())
        .map(|c| c.to_ascii_lowercase())
        .collect();
    if chars.len() < 3 {
        return Vec::new();
    }
    chars.windows(3).map(|w| w.iter().collect()).collect()
}

/// Bundles overlapping 3-character n-grams into a single `HyperVector10k`.
pub fn encode_trigrams(word: &str) -> Option<HyperVector10k> {
    let grams = extract_trigrams(word);
    if grams.is_empty() {
        return None;
    }
    let vecs: Vec<HyperVector10k> = grams.iter().map(|g| HyperVector10k::from_label(g)).collect();
    Some(HyperVector10k::bundle(&vecs))
}

fn is_stopword(word: &str) -> bool {
    matches!(
        word,
        "the" | "and" | "for" | "are" | "can" | "you" | "pls" | "please" | "help" | "los" | "las"
            | "por" | "con" | "del" | "que" | "not" | "but" | "with" | "this" | "that" | "from"
            | "have" | "has" | "was" | "were" | "what" | "when" | "how"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_and_encode_query() {
        let pack_src = r#"
            lang = "es"
            bind "filtrar" -> "filter"
            bind "pares" -> "even"
            bind "lista" -> "list"
            concept 101 = "filter even list"
            realize 101 [python] => "[x for x in items if x % 2 == 0]"
        "#;
        let pack = LangRulePack::parse(pack_src).expect("valid .lang pack");
        let query = pack.encode_query("filtrar los pares de la lista");
        let en_concept = encode_concept_tokens(&["filter", "even", "list"]);
        assert!((query.similarity(&en_concept) - 1.0).abs() < f32::EPSILON);

        // Typo + unlisted subword fallback ("fltrar" vs "filtrar" / "declined" vs "declind")
        let q1 = pack.encode_query("bank declined card");
        let q2 = pack.encode_query("bank declind card");
        assert!(q1.similarity(&q2) > 0.78);
    }
}
