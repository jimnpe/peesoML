//! Dictionary forms to try when a word has no exact concept: a table of irregular English
//! verbs, nouns and comparatives, then suffix rules (-s, -es, -ies, -ed, -ing, -ly). Each
//! candidate must still be an exact concept to count; nothing here guesses a concept.

/// Irregular forms → dictionary form.
const IRREGULAR: &[(&str, &str)] = &[
    ("began", "begin"), ("begun", "begin"), ("stood", "stand"), ("showed", "show"), ("shown", "show"),
    ("went", "go"), ("gone", "go"), ("came", "come"), ("saw", "see"), ("seen", "see"), ("took", "take"),
    ("taken", "take"), ("gave", "give"), ("given", "give"), ("found", "find"), ("thought", "think"),
    ("brought", "bring"), ("bought", "buy"), ("caught", "catch"), ("taught", "teach"), ("fought", "fight"),
    ("sought", "seek"), ("told", "tell"), ("sold", "sell"), ("held", "hold"), ("felt", "feel"),
    ("kept", "keep"), ("meant", "mean"), ("met", "meet"), ("paid", "pay"), ("sent", "send"),
    ("spent", "spend"), ("built", "build"), ("lost", "lose"), ("led", "lead"), ("fell", "fall"),
    ("fallen", "fall"), ("knew", "know"), ("known", "know"), ("grew", "grow"), ("grown", "grow"),
    ("threw", "throw"), ("thrown", "throw"), ("drew", "draw"), ("drawn", "draw"), ("flew", "fly"),
    ("flown", "fly"), ("wrote", "write"), ("written", "write"), ("rose", "rise"), ("risen", "rise"),
    ("rode", "ride"), ("ridden", "ride"), ("drove", "drive"), ("driven", "drive"), ("spoke", "speak"),
    ("spoken", "speak"), ("broke", "break"), ("broken", "break"), ("chose", "choose"), ("chosen", "choose"),
    ("froze", "freeze"), ("frozen", "freeze"), ("woke", "wake"), ("wore", "wear"), ("worn", "wear"),
    ("tore", "tear"), ("torn", "tear"), ("swore", "swear"), ("sworn", "swear"), ("bore", "bear"),
    ("borne", "bear"), ("ate", "eat"), ("eaten", "eat"), ("ran", "run"), ("sang", "sing"), ("sung", "sing"),
    ("sank", "sink"), ("sunk", "sink"), ("swam", "swim"), ("drank", "drink"), ("drunk", "drink"),
    ("rang", "ring"), ("rung", "ring"), ("got", "get"), ("gotten", "get"), ("forgot", "forget"),
    ("forgotten", "forget"), ("hid", "hide"), ("hidden", "hide"), ("slid", "slide"), ("sat", "sit"),
    ("struck", "strike"), ("stricken", "strike"), ("stuck", "stick"), ("hung", "hang"), ("dug", "dig"),
    ("won", "win"), ("shot", "shoot"), ("fed", "feed"), ("bred", "breed"), ("fled", "flee"),
    ("slept", "sleep"), ("swept", "sweep"), ("wept", "weep"), ("crept", "creep"), ("dealt", "deal"),
    ("lent", "lend"), ("bent", "bend"), ("understood", "understand"), ("withstood", "withstand"),
    ("became", "become"), ("overcame", "overcome"), ("arose", "arise"), ("arisen", "arise"),
    ("beheld", "behold"), ("shook", "shake"), ("shaken", "shake"), ("stole", "steal"), ("stolen", "steal"),
    ("mistook", "mistake"), ("mistaken", "mistake"), ("undertook", "undertake"), ("laid", "lay"),
    ("slain", "slay"), ("slew", "slay"), ("sprang", "spring"), ("sprung", "spring"), ("strove", "strive"),
    ("striven", "strive"), ("forgave", "forgive"), ("forgiven", "forgive"), ("forbade", "forbid"),
    ("forbidden", "forbid"), ("lit", "light"), ("dreamt", "dream"), ("knelt", "kneel"), ("leapt", "leap"),
    ("spun", "spin"), ("swung", "swing"), ("clung", "cling"), ("flung", "fling"), ("stung", "sting"),
    ("wrung", "wring"), ("men", "man"), ("women", "woman"), ("children", "child"), ("feet", "foot"),
    ("teeth", "tooth"), ("geese", "goose"), ("mice", "mouse"), ("oxen", "ox"), ("lives", "life"),
    ("wives", "wife"), ("knives", "knife"), ("leaves", "leaf"), ("halves", "half"), ("wolves", "wolf"),
    ("selves", "self"), ("shelves", "shelf"), ("thieves", "thief"), ("loaves", "loaf"), ("calves", "calf"),
    ("phenomena", "phenomenon"), ("criteria", "criterion"), ("indices", "index"), ("analyses", "analysis"),
    ("crises", "crisis"), ("fungi", "fungus"), ("cacti", "cactus"), ("radii", "radius"),
    ("brethren", "brother"), ("better", "good"), ("best", "good"), ("worse", "bad"), ("worst", "bad"),
];

/// The dictionary form of an irregular word, if the table has it.
pub fn irregular(word: &str) -> Option<&'static str> {
    IRREGULAR.iter().find(|(w, _)| *w == word).map(|(_, l)| *l)
}

/// `stem + "e"` for an -ed/-ing word whose stem ends consonant-vowel-consonant
/// ("dined" → "dine", "hoping" → "hope").
pub fn silent_e_form(word: &str) -> Option<String> {
    let stem = word.strip_suffix("ed").or_else(|| word.strip_suffix("ing"))?;
    ends_cvc(stem).then(|| format!("{stem}e"))
}

fn push(out: &mut Vec<String>, w: String) {
    if w.chars().count() >= 3 && !out.contains(&w) {
        out.push(w);
    }
}

fn undouble(stem: &str) -> Option<String> {
    let b = stem.as_bytes();
    (b.len() >= 4 && b[b.len() - 1] == b[b.len() - 2] && !b"aeiouls".contains(&b[b.len() - 1]))
        .then(|| stem[..stem.len() - 1].to_string())
}

fn ends_cvc(stem: &str) -> bool {
    let b = stem.as_bytes();
    let vowel = |c: u8| b"aeiou".contains(&c);
    b.len() >= 3 && !vowel(b[b.len() - 3]) && vowel(b[b.len() - 2]) && !vowel(b[b.len() - 1]) && !b"wxy".contains(&b[b.len() - 1])
}

/// Candidate dictionary forms of `word`, most likely first. Does not include `word` itself.
pub fn lemma_candidates(word: &str) -> Vec<String> {
    let mut out = Vec::new();
    if let Some((_, lemma)) = IRREGULAR.iter().find(|(w, _)| *w == word) {
        push(&mut out, (*lemma).to_string());
    }
    if let Some(stem) = word.strip_suffix("ies") {
        push(&mut out, format!("{stem}y"));
    }
    if let Some(stem) = word.strip_suffix("es") {
        push(&mut out, stem.to_string());
    }
    if let Some(stem) = word.strip_suffix('s').filter(|_| !word.ends_with("ss") && !word.ends_with("us")) {
        push(&mut out, stem.to_string());
    }
    if let Some(stem) = word.strip_suffix("ied") {
        push(&mut out, format!("{stem}y"));
    }
    for suffix in ["ed", "ing"] {
        if let Some(stem) = word.strip_suffix(suffix) {
            // "spared" is "spare" rather than "spar": after consonant-vowel-consonant, try
            // the silent e first ("assured", "hoping"); otherwise the bare stem ("formed").
            if ends_cvc(stem) {
                push(&mut out, format!("{stem}e"));
                push(&mut out, stem.to_string());
            } else {
                push(&mut out, stem.to_string());
                push(&mut out, format!("{stem}e"));
            }
            if let Some(u) = undouble(stem) {
                push(&mut out, u);
            }
        }
    }
    if let Some(stem) = word.strip_suffix("ily") {
        push(&mut out, format!("{stem}y"));
    }
    if let Some(stem) = word.strip_suffix("ly") {
        push(&mut out, stem.to_string());
        if let Some(s) = stem.strip_suffix('l').filter(|_| word.ends_with("lly")) {
            push(&mut out, format!("{s}l"));
        }
        push(&mut out, format!("{stem}le"));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn irregular_forms_and_suffix_rules() {
        assert_eq!(lemma_candidates("began")[0], "begin");
        assert_eq!(lemma_candidates("men")[0], "man");
        assert!(lemma_candidates("stopped").contains(&"stop".to_string()));
        assert_eq!(lemma_candidates("hoped")[0], "hope");
        assert_eq!(lemma_candidates("spared")[0], "spare");
        assert_eq!(lemma_candidates("formed")[0], "form");
        assert!(lemma_candidates("running").contains(&"run".to_string()));
        assert!(lemma_candidates("berries").contains(&"berry".to_string()));
        assert!(lemma_candidates("grimly").contains(&"grim".to_string()));
        assert!(lemma_candidates("gently").contains(&"gentle".to_string()));
        assert!(lemma_candidates("glass").is_empty());
        assert_eq!(silent_e_form("dined").as_deref(), Some("dine"));
        assert_eq!(silent_e_form("changed"), None);
    }
}
