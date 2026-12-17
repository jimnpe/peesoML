//! `wonder inspect-matching`: a read-only look at how paragraphs are matched to concepts.
//!
//! Book text is fetched again into memory only, printed, and dropped; nothing is written to
//! the data directory. Used to judge matching quality by eye, not to train anything.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::io;

use crate::encode::memory::ConceptMemory;
use crate::encode::{MatchKind, ParagraphMatches, match_paragraph};
use crate::eval::splitmix;
use crate::fetch::paragraphs::split_paragraphs;
use crate::fetch::source::BookSource;
use crate::fetch::strip::strip_boilerplate;

/// Fuzzy matches below this trigram similarity are listed separately.
pub const LOW_CONFIDENCE: f32 = 0.8;

pub struct Inspected {
    pub book_id: u32,
    pub paragraph_index: usize,
    pub text: String,
    pub matches: ParagraphMatches,
    /// For each fuzzy match: (surface word, vocabulary word, similarity).
    pub fuzzy: Vec<(String, String, f32)>,
}

/// One random paragraph from each of up to `count` books (shuffled by `seed`).
pub fn inspect(
    book_ids: &[u32],
    source: &mut dyn BookSource,
    memory: &mut ConceptMemory,
    count: usize,
    seed: u64,
    min_words: usize,
) -> io::Result<Vec<Inspected>> {
    let mut order: Vec<u32> = book_ids.to_vec();
    order.sort_by_key(|&id| splitmix(seed ^ u64::from(id)));
    let mut out = Vec::new();
    for id in order {
        if out.len() >= count {
            break;
        }
        let Some(text) = source.fetch_text(id, 16 << 20)? else { continue };
        let paras = strip_boilerplate(&text).map(|b| split_paragraphs(&b, min_words)).unwrap_or_default();
        drop(text);
        if paras.is_empty() {
            continue;
        }
        let index = (splitmix(seed.wrapping_add(u64::from(id))) % paras.len() as u64) as usize;
        let text = paras[index].text.clone();
        let matches = match_paragraph(memory, &text);
        let fuzzy = matches
            .matches
            .iter()
            .filter(|m| m.kind == MatchKind::Fuzzy)
            .filter_map(|m| memory.fuzzy_detail(&m.surface).map(|(w, s)| (m.surface.clone(), w, s)))
            .collect();
        out.push(Inspected { book_id: id, paragraph_index: index, text, matches, fuzzy });
    }
    Ok(out)
}

fn kind_tag(kind: &MatchKind) -> &'static str {
    match kind {
        MatchKind::Phrase => "phrase",
        MatchKind::Exact => "",
        MatchKind::Singular => "singular",
        MatchKind::Fuzzy => "fuzzy",
    }
}

pub fn format_inspection(items: &[Inspected], names: &HashMap<u64, String>, titles: &HashMap<u32, String>) -> String {
    let mut s = String::new();
    let total_words: usize = items.iter().map(|i| i.matches.content_words).sum();
    let covered: usize = items.iter().flat_map(|i| &i.matches.matches).map(|m| m.words).sum();
    let fuzzy: Vec<_> = items.iter().flat_map(|i| &i.fuzzy).collect();
    let low = fuzzy.iter().filter(|f| f.2 < LOW_CONFIDENCE).count();
    let _ = writeln!(
        s,
        "{} paragraphs, {} content words, overall match rate {:.2}; {} fuzzy matches, {} below {LOW_CONFIDENCE}.\n",
        items.len(),
        total_words,
        if total_words == 0 { 0.0 } else { covered as f32 / total_words as f32 },
        fuzzy.len(),
        low
    );
    for (n, item) in items.iter().enumerate() {
        let title = titles.get(&item.book_id).map_or("", String::as_str);
        let _ = writeln!(
            s,
            "## {}. Book {} ({title}), paragraph {}\n\nMatch rate {:.2} ({} of {} content words)\n",
            n + 1,
            item.book_id,
            item.paragraph_index,
            item.matches.match_rate(),
            item.matches.matches.iter().map(|m| m.words).sum::<usize>(),
            item.matches.content_words
        );
        let _ = writeln!(s, "> {}\n", item.text.replace('\n', " "));
        let concepts: Vec<String> = item
            .matches
            .matches
            .iter()
            .map(|m| {
                let name = names.get(&m.concept).cloned().unwrap_or_else(|| format!("#{:x}", m.concept));
                let tag = kind_tag(&m.kind);
                let shown = if name == m.surface { name } else { format!("{} → {name}", m.surface) };
                if tag.is_empty() { shown } else { format!("{shown} ({tag})") }
            })
            .collect();
        let _ = writeln!(s, "Concepts: {}\n", concepts.join(", "));
        if !item.matches.unmatched.is_empty() {
            let _ = writeln!(s, "Unmatched: {}\n", item.matches.unmatched.join(", "));
        }
        let lows: Vec<String> = item
            .fuzzy
            .iter()
            .filter(|f| f.2 < LOW_CONFIDENCE)
            .map(|(w, v, sim)| format!("{w} → {v} ({sim:.2})"))
            .collect();
        let _ = writeln!(s, "Fuzzy below {LOW_CONFIDENCE}: {}\n", if lows.is_empty() { "none".to_string() } else { lows.join(", ") });
    }
    s
}
