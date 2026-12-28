use fs_err as fs;
use std::io;
use std::path::Path;

use hdc_math::HyperVector10k;

use crate::{LangRulePack, RealizeRule, encode_concept_tokens};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SeedTriple {
    pub id: u64,
    pub layer: u8,
    pub cause: String,
    pub effect: String,
    pub tokens: Vec<String>,
    pub response: String,
}

/// Parsed common-sense seed graph specification and corresponding `LangRulePack`.
#[derive(Clone, Debug, Default)]
pub struct SeedGraphSpec {
    pub triples: Vec<SeedTriple>,
    pub pack: LangRulePack,
}

fn unquote_toml(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.len() >= 2 && trimmed.starts_with('"') && trimmed.ends_with('"') {
        Ok(trimmed[1..trimmed.len() - 1].to_string())
    } else {
        Err(format!("expected quoted TOML string, got `{trimmed}`"))
    }
}

fn parse_string_array(raw: &str) -> Result<Vec<String>, String> {
    let trimmed = raw.trim();
    if !trimmed.starts_with('[') || !trimmed.ends_with(']') {
        return Err(format!("expected TOML array, got `{trimmed}`"));
    }
    let inner = trimmed[1..trimmed.len() - 1].trim();
    if inner.is_empty() {
        return Ok(Vec::new());
    }
    inner
        .split(',')
        .map(|item| Ok(unquote_toml(item)?.to_ascii_lowercase()))
        .collect()
}

fn strip_toml_comment(line: &str) -> &str {
    let mut in_quotes = false;
    for (idx, ch) in line.char_indices() {
        if ch == '"' {
            in_quotes = !in_quotes;
        } else if ch == '#' && !in_quotes {
            return &line[..idx];
        }
    }
    line
}

impl SeedGraphSpec {
    pub fn from_file(path: &Path) -> io::Result<Self> {
        let content = fs::read_to_string(path)?;
        Self::from_toml_str(&content).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
    }

    /// Parses `[bindings]` and `[[triple]]` sections from `common_sense_seed.toml`.
    pub fn from_toml_str(source: &str) -> Result<Self, String> {
        let mut spec = Self::default();
        spec.pack.lang = "en".to_string();

        enum Section {
            None,
            Bindings,
            Triple,
        }

        let mut section = Section::None;
        let mut current: Option<SeedTriple> = None;

        let finalize_triple = |cur: Option<SeedTriple>, spec: &mut SeedGraphSpec| -> Result<(), String> {
            if let Some(triple) = cur {
                if triple.id == 0 || triple.cause.is_empty() || triple.effect.is_empty() {
                    return Err("incomplete [[triple]] block in seed TOML".to_string());
                }
                let cause_id = triple.id * 10;
                let effect_id = triple.id * 10 + 1;
                let token_refs: Vec<&str> = triple.tokens.iter().map(String::as_str).collect();
                let effect_tokens: Vec<&str> = triple.effect.split('_').collect();

                for tok in &triple.tokens {
                    spec.pack.bindings.insert(tok.clone(), tok.clone());
                }

                let cause_vec = encode_concept_tokens(&token_refs);
                let effect_vec = encode_concept_tokens(&effect_tokens).permute(1);
                spec.pack.concepts.insert(cause_id, cause_vec);
                spec.pack.concepts.insert(effect_id, effect_vec);

                let formatted = format!(
                    "[L{}] {} -> {}: {}",
                    triple.layer, triple.cause, triple.effect, triple.response
                );
                for concept_id in [cause_id, effect_id] {
                    for target_lang in ["text", "cli"] {
                        spec.pack.realizations.push(RealizeRule {
                            concept_id,
                            target_lang: target_lang.to_string(),
                            snippet: formatted.clone(),
                        });
                    }
                }
                spec.triples.push(triple);
            }
            Ok(())
        };

        for (line_idx, raw_line) in source.lines().enumerate() {
            let line = strip_toml_comment(raw_line).trim();
            if line.is_empty() {
                continue;
            }
            let line_no = line_idx + 1;

            if line == "[bindings]" {
                finalize_triple(current.take(), &mut spec)?;
                section = Section::Bindings;
                continue;
            }
            if line == "[[triple]]" {
                finalize_triple(current.take(), &mut spec)?;
                section = Section::Triple;
                current = Some(SeedTriple {
                    id: 0,
                    layer: 1,
                    cause: String::new(),
                    effect: String::new(),
                    tokens: Vec::new(),
                    response: String::new(),
                });
                continue;
            }

            let (k_raw, v_raw) = line
                .split_once('=')
                .ok_or_else(|| format!("line {line_no}: expected `key = value`"))?;
            let key = k_raw.trim();

            match section {
                Section::Bindings => {
                    let surface = unquote_toml(key)?.to_ascii_lowercase();
                    let canonical = unquote_toml(v_raw)?.to_ascii_lowercase();
                    spec.pack.bindings.insert(surface, canonical);
                }
                Section::Triple => {
                    let triple = current
                        .as_mut()
                        .ok_or_else(|| format!("line {line_no}: missing [[triple]]"))?;
                    match key {
                        "id" => {
                            triple.id = v_raw
                                .trim()
                                .parse()
                                .map_err(|_| format!("line {line_no}: invalid id"))?;
                        }
                        "layer" => {
                            triple.layer = v_raw
                                .trim()
                                .parse()
                                .map_err(|_| format!("line {line_no}: invalid layer"))?;
                        }
                        "cause" => triple.cause = unquote_toml(v_raw)?,
                        "effect" => triple.effect = unquote_toml(v_raw)?,
                        "tokens" => triple.tokens = parse_string_array(v_raw)?,
                        "response" => triple.response = unquote_toml(v_raw)?,
                        other => {
                            return Err(format!("line {line_no}: unknown triple key `{other}`"));
                        }
                    }
                }
                Section::None => {
                    return Err(format!("line {line_no}: key `{key}` outside section"));
                }
            }
        }

        finalize_triple(current.take(), &mut spec)?;
        Ok(spec)
    }

    /// Returns the cause `HyperVector10k` for a given triple.
    pub fn cause_vector(&self, triple: &SeedTriple) -> HyperVector10k {
        let refs: Vec<&str> = triple.tokens.iter().map(String::as_str).collect();
        encode_concept_tokens(&refs)
    }

    /// Returns the role-permuted effect `HyperVector10k` for a given triple.
    pub fn effect_vector(&self, triple: &SeedTriple) -> HyperVector10k {
        let refs: Vec<&str> = triple.effect.split('_').collect();
        encode_concept_tokens(&refs).permute(1)
    }
}
