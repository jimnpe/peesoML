pub mod seed;

use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::Path;

use hdc_math::HyperVector10k;
use snn_kernel::SnnKernel;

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
                let rhs = rest
                    .trim_start()
                    .strip_prefix('=')
                    .ok_or_else(|| format!("line {line_no}: expected `lang = \"...\"`"))?;
                pack.lang = unquote(rhs)?;
            } else if let Some(rest) = line.strip_prefix("bind") {
                let (lhs, rhs) = rest
                    .split_once("->")
                    .ok_or_else(|| format!("line {line_no}: expected `bind \"a\" -> \"b\"`"))?;
                let surface = unquote(lhs)?.to_ascii_lowercase();
                let canonical = unquote(rhs)?.to_ascii_lowercase();
                pack.bindings.insert(surface, canonical);
            } else if let Some(rest) = line.strip_prefix("concept") {
                let (id_part, tokens_part) = rest
                    .split_once('=')
                    .ok_or_else(|| format!("line {line_no}: expected `concept ID = \"...\"`"))?;
                let concept_id: u64 = id_part
                    .trim()
                    .parse()
                    .map_err(|_| format!("line {line_no}: invalid concept id `{}`", id_part.trim()))?;
                let token_str = unquote(tokens_part)?;
                let tokens: Vec<&str> = token_str.split_whitespace().collect();
                pack.concepts
                    .insert(concept_id, encode_concept_tokens(&tokens));
            } else if let Some(rest) = line.strip_prefix("realize") {
                let (head, snippet_raw) = rest
                    .split_once("=>")
                    .ok_or_else(|| format!("line {line_no}: expected `realize ID [lang] => \"...\"`"))?;
                let head = head.trim();
                let open = head
                    .find('[')
                    .ok_or_else(|| format!("line {line_no}: missing `[target_lang]`"))?;
                let close = head
                    .find(']')
                    .ok_or_else(|| format!("line {line_no}: missing `]`"))?;
                if close <= open {
                    return Err(format!("line {line_no}: malformed `[target_lang]`"));
                }
                let concept_id: u64 = head[..open]
                    .trim()
                    .parse()
                    .map_err(|_| format!("line {line_no}: invalid concept id"))?;
                let target_lang = head[open + 1..close].trim().to_ascii_lowercase();
                let snippet = unquote(snippet_raw)?;
                pack.realizations.push(RealizeRule {
                    concept_id,
                    target_lang,
                    snippet,
                });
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

    /// Translates external natural-language text, AST tokens, or canonical URIs into a `HyperVector10k`.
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

        let mut bound_vecs = Vec::new();
        for raw_token in text.split(|c: char| !c.is_alphanumeric() && c != '_') {
            if raw_token.is_empty() {
                continue;
            }
            let lower = raw_token.to_ascii_lowercase();
            if let Some(canonical) = self.bindings.get(&lower) {
                bound_vecs.push(HyperVector10k::from_label(canonical));
            }
        }
        HyperVector10k::bundle(&bound_vecs)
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
            {
                let replace = match best {
                    None => true,
                    Some((best_pot, best_tick, _)) => {
                        potential > best_pot || (potential == best_pot && spike_tick > best_tick)
                    }
                };
                if replace {
                    best = Some((potential, spike_tick, rule.snippet.as_str()));
                }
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
                let replace = match best {
                    None => true,
                    Some((_, _, best_score, _)) => score > best_score,
                };
                if replace {
                    best = Some((concept_id, potential, score, rule.snippet.as_str()));
                }
            }
        }

        best.map(|(id, pot, _, snippet)| (id, pot, snippet.to_string()))
    }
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
        assert_eq!(pack.lang, "es");

        let query = pack.encode_query("filtrar los pares de la lista");
        let en_concept = encode_concept_tokens(&["filter", "even", "list"]);
        assert!((query.similarity(&en_concept) - 1.0).abs() < f32::EPSILON);
        assert_eq!(pack.concepts.get(&101), Some(&en_concept));
    }
}
