//! Removes the Project Gutenberg header, footer and license text from a plain-text eBook.
//!
//! Gutenberg has used several marker styles over the years. We accept:
//! - `*** START OF THE/THIS PROJECT GUTENBERG EBOOK ... ***` (and the `***START` spelling),
//! - the 1990s small-print header ending in `*END*THE SMALL PRINT!...*END*`,
//! - `*** END OF THE/THIS PROJECT GUTENBERG EBOOK ... ***`,
//! - `End of the Project Gutenberg EBook of ...` / `End of Project Gutenberg's ...`.
//!
//! A book with no recognisable start marker is rejected (`None`) rather than risk learning
//! from license text.

/// Paragraph openers that are transcription credits, not part of the book.
const CREDIT_PREFIXES: &[&str] = &[
    "produced by",
    "e-text prepared by",
    "etext prepared by",
    "this etext was prepared by",
    "this ebook was produced by",
    "transcribed from",
    "transcribed by",
    "transcriber's note",
    "transcriber’s note",
    "[transcriber's note",
    "[transcriber’s note",
];

fn is_start_marker(lower: &str) -> bool {
    let t = lower.trim_start();
    (t.starts_with('*') && t.contains("start of") && t.contains("project gutenberg"))
        || (t.starts_with("*end*") && t.contains("small print"))
}

fn is_end_marker(lower: &str) -> bool {
    let t = lower.trim_start();
    (t.starts_with('*') && t.contains("end of") && t.contains("project gutenberg"))
        || t.starts_with("end of the project gutenberg")
        || t.starts_with("end of project gutenberg")
        || t.starts_with("end of this project gutenberg")
}

/// Returns the body of the book between the Gutenberg start and end markers, with
/// leading transcription credits and any stray Gutenberg paragraphs removed.
/// Line endings are normalised to `\n`.
pub fn strip_boilerplate(raw: &str) -> Option<String> {
    let text = raw.trim_start_matches('\u{feff}').replace("\r\n", "\n").replace('\r', "\n");
    let lines: Vec<&str> = text.lines().map(str::trim_end).collect();

    let mut start = None;
    for (i, line) in lines.iter().enumerate() {
        if is_start_marker(&line.to_lowercase()) {
            // A later START marker wins (small-print header followed by a modern marker).
            start = Some(i + 1);
        } else if start.is_some() && is_end_marker(&line.to_lowercase()) {
            break;
        }
    }
    let start = start?;
    let end = lines[start..]
        .iter()
        .position(|l| is_end_marker(&l.to_lowercase()))
        .map_or(lines.len(), |p| start + p);

    let body = lines[start..end].join("\n");
    let mut kept: Vec<&str> = Vec::new();
    let mut in_front_matter = true;
    for block in body.split("\n\n") {
        let trimmed = block.trim();
        if trimmed.is_empty() {
            continue;
        }
        let lower = trimmed.to_lowercase();
        if lower.contains("gutenberg") {
            continue;
        }
        if in_front_matter && CREDIT_PREFIXES.iter().any(|p| lower.starts_with(p)) {
            continue;
        }
        in_front_matter = false;
        kept.push(trimmed);
    }
    Some(kept.join("\n\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_text_without_start_marker() {
        assert!(strip_boilerplate("Just some text.\n\nMore text.").is_none());
    }

    #[test]
    fn keeps_body_and_drops_credits_and_footer() {
        let raw = "Header\r\n*** START OF THE PROJECT GUTENBERG EBOOK X ***\r\n\r\nProduced by \
                   Someone\r\n\r\nThe body line.\r\n\r\n*** END OF THE PROJECT GUTENBERG EBOOK X \
                   ***\r\nLicense text.";
        assert_eq!(strip_boilerplate(raw).unwrap(), "The body line.");
    }
}
