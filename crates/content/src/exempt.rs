//! What a text is about that makes it no adult content: a plain statement about abuse, a crime,
//! a law, history, health or an attitude. `data/content/adult-exempt.txt` is the reviewed list.

use crate::levels::{parse, words};

#[derive(Clone, Debug, Default)]
pub(crate) struct Exempt {
    crime: Vec<Vec<String>>,
    about: Vec<Vec<String>>,
    minors: Vec<Vec<String>>,
    explicit: Vec<Vec<String>>,
    not_signs: Vec<Vec<String>>,
}

impl Exempt {
    /// The list, in its sections ("[crime]", "[about]", "[not a sign]", "[minors]", "[explicit]").
    pub(crate) fn parse(text: &str) -> Self {
        let section = |name: &str| {
            let body: Vec<&str> = text.lines().skip_while(|l| l.trim() != name).skip(1).take_while(|l| !l.starts_with('[')).collect();
            parse(&body.join("\n"))
        };
        Self { crime: section("[crime]"), about: section("[about]"), minors: section("[minors]"), explicit: section("[explicit]"), not_signs: section("[not a sign]") }
    }

    /// Whether `text` ("word: definition", or any reply) is such a statement. Nothing explicit ever
    /// is. One that names a minor is, only when the definition itself says it is abuse or a crime.
    pub(crate) fn plain(&self, text: &str) -> bool {
        let found = |w: &[String], list: &[Vec<String>]| list.iter().any(|p| w.windows(p.len()).any(|x| x == p.as_slice()));
        let w = words(text);
        if found(&w, &self.explicit) {
            return false;
        }
        if found(&w, &self.minors) {
            return found(&self.signs_of(&words(text.split_once(": ").map_or(text, |t| t.1))), &self.crime);
        }
        let said = self.signs_of(&w);
        found(&said, &self.crime) || found(&said, &self.about)
    }

    /// `w` without the phrases that are no sign though a word of them is one.
    fn signs_of(&self, w: &[String]) -> Vec<String> {
        let mut out = Vec::new();
        let mut at = 0;
        while at < w.len() {
            match self.not_signs.iter().find(|p| w[at..].starts_with(p)) {
                Some(p) => at += p.len(),
                None => {
                    out.push(w[at].clone());
                    at += 1;
                }
            }
        }
        out
    }
}
