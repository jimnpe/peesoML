//! `wonder inspect-matching`: a read-only look at how paragraphs are matched to concepts,
//! with the Phase 2 matcher ("before") next to the current one ("after").
//!
//! Book text is fetched again into memory only, printed, and dropped; nothing is written to
//! the data directory. Used to judge matching quality by eye, not to train anything.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::io;

use crate::encode::filter::skip_reason;
use crate::encode::memory::ConceptMemory;
use crate::encode::{MatchKind, ParagraphMatches, match_paragraph, match_paragraph_legacy};
use crate::eval::splitmix;
use crate::fetch::paragraphs::split_paragraphs;
use crate::fetch::source::BookSource;
use crate::fetch::strip::strip_boilerplate;

/// Fuzzy matches below this trigram similarity are listed separately.
pub const LOW_CONFIDENCE: f32 = 0.8;

/// One matcher's view of a paragraph: its matches and, for each fuzzy match, the
/// vocabulary word it picked and the similarity.
pub struct View {
    pub matches: ParagraphMatches,
    pub fuzzy: HashMap<String, (String, f32)>,
}

pub struct Inspected {
    pub book_id: u32,
    pub paragraph_index: usize,
    pub text: String,
    pub skipped: Option<&'static str>,
    pub before: View,
    pub after: View,
}

fn view(memory: &mut ConceptMemory, text: &str, legacy: bool) -> View {
    let matches = if legacy { match_paragraph_legacy(memory, text) } else { match_paragraph(memory, text) };
    let fuzzy = matches
        .matches
        .iter()
        .filter(|m| m.kind == MatchKind::Fuzzy)
        .filter_map(|m| memory.fuzzy_detail(&m.surface).map(|d| (m.surface.clone(), d)))
        .collect();
    View { matches, fuzzy }
}

/// One random paragraph from each of up to `count` books (shuffled by `seed`), matched by
/// `legacy` (the Phase 2 matcher) and by `current`.
pub fn inspect(
    book_ids: &[u32],
    source: &mut dyn BookSource,
    legacy: &mut ConceptMemory,
    current: &mut ConceptMemory,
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
        let before = view(legacy, &text, true);
        let after = view(current, &text, false);
        out.push(Inspected { book_id: id, paragraph_index: index, skipped: skip_reason(&text), text, before, after });
    }
    Ok(out)
}

fn kind_tag(kind: &MatchKind) -> &'static str {
    match kind {
        MatchKind::Phrase => "phrase",
        MatchKind::Exact => "exact",
        MatchKind::Lemma => "lemma",
        MatchKind::Fuzzy => "fuzzy",
    }
}

/// Every match as `paragraph, matcher, surface, concept name, kind, fuzzy similarity` (TSV),
/// for marking each one correct or wrong.
pub fn matches_tsv(items: &[Inspected], memory: &ConceptMemory) -> String {
    let mut s = String::from("paragraph\tmatcher\tsurface\tconcept\tkind\tfuzzy_similarity\n");
    for (n, item) in items.iter().enumerate() {
        for (label, v) in [("before", &item.before), ("after", &item.after)] {
            if label == "after" && item.skipped.is_some() {
                continue;
            }
            for m in &v.matches.matches {
                let name = memory.name_of(m.concept).unwrap_or("?");
                let sim = v.fuzzy.get(&m.surface).map_or(String::new(), |(_, s)| format!("{s:.2}"));
                let _ = writeln!(s, "{}\t{label}\t{}\t{name}\t{}\t{sim}", n + 1, m.surface, kind_tag(&m.kind));
            }
        }
    }
    s
}

fn describe(v: &View, memory: &ConceptMemory) -> String {
    let concepts: Vec<String> = v
        .matches
        .matches
        .iter()
        .map(|m| {
            let name = memory.name_of(m.concept).map_or_else(|| format!("#{:x}", m.concept), str::to_string);
            let shown = if name == m.surface { name } else { format!("{} → {name}", m.surface) };
            match &m.kind {
                MatchKind::Exact => shown,
                MatchKind::Fuzzy => format!("{shown} (fuzzy {:.2})", v.fuzzy.get(&m.surface).map_or(0.0, |d| d.1)),
                k => format!("{shown} ({})", kind_tag(k)),
            }
        })
        .collect();
    let mut s = format!("match rate {:.2}: {}", v.matches.match_rate(), concepts.join(", "));
    if !v.matches.names.is_empty() {
        let _ = write!(s, "\n  - Name tokens (not in the topic vector): {}", v.matches.names.join(", "));
    }
    if !v.matches.unmatched.is_empty() {
        let _ = write!(s, "\n  - Unmatched: {}", v.matches.unmatched.join(", "));
    }
    let lows: Vec<String> =
        v.fuzzy.iter().filter(|(_, d)| d.1 < LOW_CONFIDENCE).map(|(w, (c, sim))| format!("{w} → {c} ({sim:.2})")).collect();
    let _ = write!(s, "\n  - Fuzzy below {LOW_CONFIDENCE}: {}", if lows.is_empty() { "none".into() } else { lows.join(", ") });
    s
}

pub fn format_inspection(items: &[Inspected], memory: &ConceptMemory, titles: &HashMap<u32, String>) -> String {
    let mut s = String::new();
    for (n, item) in items.iter().enumerate() {
        let title = titles.get(&item.book_id).map_or("", String::as_str);
        let _ = writeln!(s, "## {}. Book {} ({title}), paragraph {}\n", n + 1, item.book_id, item.paragraph_index);
        let _ = writeln!(s, "> {}\n", item.text.replace('\n', " "));
        let _ = writeln!(s, "- **Before:** {}", describe(&item.before, memory));
        match item.skipped {
            Some(reason) => {
                let _ = writeln!(s, "- **After:** skipped by the paragraph filter ({reason})\n");
            }
            None => {
                let _ = writeln!(s, "- **After:** {}\n", describe(&item.after, memory));
            }
        }
    }
    s
}
