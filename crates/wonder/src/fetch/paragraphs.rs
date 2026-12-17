//! Splits a stripped book body into paragraphs, tracking chapter headings for source credit.

/// Default minimum number of words for a block to count as a paragraph. Shorter blocks are
/// headings, chapter numbers, signatures or ornaments and carry little to predict from.
pub const DEFAULT_MIN_WORDS: usize = 8;

/// One paragraph of a book plus the chapter it sits in, when a heading was detected.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Paragraph {
    pub chapter: Option<u32>,
    pub text: String,
}

fn roman_value(word: &str) -> Option<u32> {
    let mut total = 0u32;
    let mut prev = 0u32;
    for c in word.chars().rev() {
        let v = match c.to_ascii_lowercase() {
            'i' => 1,
            'v' => 5,
            'x' => 10,
            'l' => 50,
            'c' => 100,
            'd' => 500,
            'm' => 1000,
            _ => return None,
        };
        if v < prev {
            total = total.checked_sub(v)?;
        } else {
            total += v;
            prev = v;
        }
    }
    (total > 0).then_some(total)
}

/// Recognises `CHAPTER IV.`, `Chapter 12`, `CHAPTER THE FIRST` style headings. Returns
/// `Some(Some(n))` for a numbered heading, `Some(None)` for an unnumbered one.
fn chapter_heading(block: &str) -> Option<Option<u32>> {
    let mut words = block.split_whitespace();
    let first = words.next()?;
    if !first.trim_matches(|c: char| !c.is_alphabetic()).eq_ignore_ascii_case("chapter") {
        return None;
    }
    if block.split_whitespace().count() > 12 {
        return None;
    }
    let num = words
        .next()
        .map(|w| w.trim_matches(|c: char| !c.is_alphanumeric()))
        .and_then(|w| w.parse::<u32>().ok().or_else(|| roman_value(w)));
    Some(num)
}

/// Splits `body` on blank lines, joins each block's wrapped lines with single spaces and
/// keeps blocks with at least `min_words` words and at least one lowercase letter
/// (all-caps blocks are headings). Chapter headings set the chapter of what follows.
pub fn split_paragraphs(body: &str, min_words: usize) -> Vec<Paragraph> {
    let mut out = Vec::new();
    let mut chapter: Option<u32> = None;
    let mut current = String::new();
    let mut flush = |current: &mut String, chapter: &mut Option<u32>| {
        if let Some(num) = chapter_heading(current) {
            *chapter = num.or(Some(chapter.map_or(1, |c| c + 1)));
            current.clear();
            return;
        }
        let words = current.split_whitespace().count();
        if words >= min_words && current.chars().any(char::is_lowercase) {
            out.push(Paragraph { chapter: *chapter, text: std::mem::take(current) });
        } else {
            current.clear();
        }
    };
    for line in body.lines() {
        let line = line.trim();
        if line.is_empty() {
            flush(&mut current, &mut chapter);
            continue;
        }
        for word in line.split_whitespace() {
            if !current.is_empty() {
                current.push(' ');
            }
            current.push_str(word);
        }
    }
    flush(&mut current, &mut chapter);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn joins_wrapped_lines_and_drops_headings() {
        let body = "CHAPTER IV.\n\nThe river ran   fast\nunder the old stone bridge that night.\n\n\
                    * * *\n\nShort one.\n\nChapter 9\n\nA second chapter starts with this line.";
        let paras = split_paragraphs(body, 5);
        assert_eq!(paras.len(), 2);
        assert_eq!(paras[0].text, "The river ran fast under the old stone bridge that night.");
        assert_eq!(paras[0].chapter, Some(4));
        assert_eq!(paras[1].chapter, Some(9));
    }

    #[test]
    fn unnumbered_chapters_count_up_and_no_heading_means_unknown() {
        assert_eq!(split_paragraphs("one two three four five six", 3)[0].chapter, None);
        let body = "CHAPTER THE FIRST\n\nalpha beta gamma delta\n\nCHAPTER THE SECOND\n\nepsilon zeta eta theta";
        let paras = split_paragraphs(body, 3);
        assert_eq!(paras[0].chapter, Some(1));
        assert_eq!(paras[1].chapter, Some(2));
    }
}
