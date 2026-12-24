//! The form names are compared in: small letters, no accents, no punctuation, no leading "the".

/// Accented letters and what they are looked up as.
const PLAIN: [(&str, &str); 34] = [
    ("àáâãäåāăąǎạảấầẩẫậắằẳẵặ", "a"), ("çćĉċč", "c"), ("ďđḍ", "d"), ("èéêëēĕėęěẹẻẽếềểễệ", "e"), ("ĝğġģǧ", "g"), ("ĥħḥḫ", "h"), ("ìíîïĩīĭįıǐỉị", "i"),
    ("ĵ", "j"), ("ķ", "k"), ("ĺļľŀł", "l"), ("ṃ", "m"), ("ñńņňŋṇṅ", "n"), ("òóôõöøōŏőǒọỏốồổỗộớờởỡợơ", "o"), ("ŕŗřṛ", "r"), ("śŝşšșṣ", "s"),
    ("ţťŧțṭ", "t"), ("ùúûüũūŭůűųǔụủứừửữựư", "u"), ("ŵ", "w"), ("ýÿŷỳỵỷỹ", "y"), ("źżžẓ", "z"), ("ß", "ss"), ("æ", "ae"), ("œ", "oe"), ("þ", "th"), ("ð", "d"), ("ə", "a"),
    // Left out: marks inside names.
    ("'’‘ʼʻʿʾ`´.ʹ", ""), ("&", " and "), ("\u{300}\u{301}\u{302}\u{303}\u{304}\u{306}\u{307}\u{308}\u{30a}\u{30c}\u{323}\u{327}\u{328}", ""), ("ʽ", ""), ("ȟ", "h"), ("ǫ", "o"), ("ǰ", "j"), ("ẖ", "h"),
];

/// "St. Louis" → "saint louis"; "J. R. R. Tolkien" and "JRR Tolkien" → "jrr tolkien"; "The Beatles" → "beatles".
pub fn key(name: &str) -> String {
    let mut plain = String::with_capacity(name.len());
    for c in name.chars().flat_map(char::to_lowercase) {
        match PLAIN.iter().find(|p| !c.is_ascii_alphanumeric() && p.0.contains(c)) {
            // Initials are written with and without spaces, so a dot only parts longer words.
            Some((_, to)) => plain.push_str(to),
            None if c.is_alphanumeric() => plain.push(c),
            None => plain.push(' '),
        }
    }
    let mut out = String::with_capacity(plain.len());
    let mut last_single = false;
    let mut words = plain.split_whitespace().peekable();
    if words.peek() == Some(&"the") && plain.split_whitespace().nth(1).is_some() {
        words.next();
    }
    for w in words {
        let w = if w == "st" { "saint" } else { w };
        let single = w.chars().count() == 1 && w.chars().all(char::is_alphabetic);
        if !out.is_empty() && !(single && last_single) {
            out.push(' ');
        }
        out.push_str(w);
        last_single = single;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::key;

    #[test]
    fn different_spellings_of_a_name_meet() {
        for (a, b) in [
            ("J. R. R. Tolkien", "JRR Tolkien"), ("J.R.R. Tolkien", "j r r tolkien"), ("Beyoncé", "beyonce"), ("The Beatles", "Beatles"), ("Washington, D.C.", "washington dc"),
            ("Schindler's List", "schindlers list"), ("Łódź", "lodz"), ("São Tomé & Príncipe", "Sao Tome and Principe"), ("Spider-Man", "spider man"), ("Bjo\u{308}rk", "Björk"), ("St. Louis", "Saint Louis"),
        ] {
            assert_eq!(key(a), key(b), "{a}");
        }
        assert_eq!((key("The"), key("The The"), key(" ? ")), ("the".into(), "the".into(), String::new()));
        assert_eq!(key("北京"), "北京");
    }
}
