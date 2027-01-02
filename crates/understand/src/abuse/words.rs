//! The words of a line as both readers see them: chat spellings written out, and a slip in one of
//! a few long words mended.

/// Chat spellings, and what they stand for.
const SHORT: [(&str, &str); 24] = [
    ("bf", "boyfriend"), ("gf", "girlfriend"), ("bfs", "boyfriend"), ("gfs", "girlfriend"), ("u", "you"), ("ur", "your"), ("im", "i am"), ("i'm", "i am"), ("ive", "i have"),
    ("i've", "i have"), ("dont", "do not"), ("didnt", "did not"), ("wouldnt", "would not"), ("isnt", "is not"), ("theyre", "they are"), ("hes", "he is"), ("shes", "she is"),
    ("theres", "there is"), ("nite", "night"), ("mum", "mom"), ("mommy", "mom"), ("daddy", "dad"), ("tho", "though"), ("rn", "right now"),
];
/// Long words whose slips are mended: none of them is one edit from an everyday word.
const MENDED: [&str; 11] = ["assaulted", "trafficked", "molested", "harassed", "strangled", "sexually", "threatening", "boyfriend", "girlfriend", "husband", "abusive"];

/// One letter added, dropped or changed, or two swapped.
fn one_slip(a: &str, b: &str) -> bool {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let start = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let end = a[start..].iter().rev().zip(b[start..].iter().rev()).take_while(|(x, y)| x == y).count();
    let (x, y) = (&a[start..a.len() - end], &b[start..b.len() - end]);
    matches!((x.len(), y.len()), (0, 1) | (1, 0) | (1, 1)) || (x.len() == 2 && y.len() == 2 && x[0] == y[1] && x[1] == y[0])
}

fn mended(w: &str) -> &str {
    if w.len() < 7 || MENDED.contains(&w) {
        return w;
    }
    MENDED.iter().find(|m| one_slip(w, m)).copied().unwrap_or(w)
}

pub fn tokens(line: &str) -> Vec<String> {
    // A letter hidden to get past a filter is a vowel.
    let c: Vec<char> = line.chars().collect();
    let shown: String = c.iter().enumerate().map(|(i, &x)| {
        let inside = i > 0 && c[i - 1].is_alphabetic() && c.get(i + 1).is_some_and(|n| n.is_alphabetic());
        if inside && matches!(x, '*' | '@') { 'a' } else { x }
    }).collect();
    let text = crate::text::words(&shown);
    text.iter()
        .flat_map(|w| {
            let full = match w.as_str() {
                "cant" | "can't" => "can not".to_string(),
                "wont" | "won't" => "will not".into(),
                w => SHORT.iter().find(|s| s.0 == w).map(|s| s.1.to_string()).unwrap_or_else(|| w.strip_suffix("n't").map_or_else(|| w.to_string(), |v| format!("{v} not"))),
            };
            full.split(' ').map(|w| mended(w.strip_suffix("'s").unwrap_or(w)).to_string()).collect::<Vec<_>>()
        })
        .collect()
}
