//! A guess at what kind of line this is, for wordings the grammar doesn't cover: a linear
//! classifier (softmax regression) over a line's words, word pairs and letter groups. It is
//! trained by `peeso-cli train-guess` and shipped as `data/understand/intents.bin`. Its word is
//! never final: a question it recognises is asked back ("Did you mean …?").
//!
//! The file: a line `peeso-intents 1 <bits> <class>,<class>,…`, one f32 scale, then one i8 weight
//! per feature bucket and class.

use std::io;
use std::sync::LazyLock;

use crate::text::words;

const MAGIC: &str = "peeso-intents 1";
/// The class of everything that isn't for peesoML.
pub const NONE: &str = "none";

pub struct Guesser {
    pub classes: Vec<String>,
    bits: u32,
    scale: f32,
    weights: Vec<i8>,
}

/// A class and how likely it is, with the runner-up's share.
#[derive(Clone, Debug, PartialEq)]
pub struct Guess {
    pub class: String,
    pub p: f32,
    pub next: f32,
}

fn hash(parts: &[&[u8]], bits: u32) -> usize {
    // FNV-1a, folded to the table's size.
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in parts.iter().flat_map(|p| p.iter().chain(&[0xff])) {
        h = (h ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3);
    }
    ((h ^ (h >> 32)) & ((1 << bits) - 1)) as usize
}

/// The buckets of a line's words, neighbouring words and groups of three to five letters.
pub fn features(line: &str, bits: u32) -> Vec<usize> {
    let w = words(line);
    let mut out = Vec::with_capacity(w.len() * 12);
    for (i, x) in w.iter().enumerate() {
        out.push(hash(&[b"w", x.as_bytes()], bits));
        let before = if i == 0 { "<" } else { &w[i - 1] };
        out.push(hash(&[b"b", before.as_bytes(), x.as_bytes()], bits));
        let padded: Vec<u8> = [b"<", x.as_bytes(), b">"].concat();
        for n in 3..=5 {
            out.extend(padded.windows(n).map(|g| hash(&[b"c", g], bits)));
        }
    }
    if let Some(last) = w.last() {
        out.push(hash(&[b"b", last.as_bytes(), b">"], bits));
    }
    out.sort_unstable();
    out.dedup();
    out
}

pub fn softmax(scores: &mut [f32]) {
    let top = scores.iter().copied().fold(f32::MIN, f32::max);
    scores.iter_mut().for_each(|s| *s = (*s - top).exp());
    let sum: f32 = scores.iter().sum();
    scores.iter_mut().for_each(|s| *s /= sum);
}

impl Guesser {
    /// From trained weights, `classes.len()` per bucket.
    pub fn new(classes: Vec<String>, bits: u32, weights: &[f32]) -> Self {
        let scale = weights.iter().fold(1e-6f32, |m, w| m.max(w.abs())) / 127.0;
        Self { classes, bits, scale, weights: weights.iter().map(|w| (w / scale).round() as i8).collect() }
    }

    pub fn read(bytes: &[u8]) -> io::Result<Self> {
        let bad = |m: &str| io::Error::new(io::ErrorKind::InvalidData, format!("intent classifier: {m}"));
        let end = bytes.iter().position(|b| *b == b'\n').ok_or_else(|| bad("no header"))?;
        let head = std::str::from_utf8(&bytes[..end]).ok().and_then(|h| h.strip_prefix(MAGIC)).ok_or_else(|| bad("unknown format"))?;
        let (bits, classes) = head.trim().split_once(' ').ok_or_else(|| bad("short header"))?;
        let bits: u32 = bits.parse().ok().filter(|b| *b <= 20).ok_or_else(|| bad("wrong size"))?;
        let classes: Vec<String> = classes.split(',').map(str::to_string).collect();
        let body = &bytes[end + 1..];
        if body.len() != 4 + (classes.len() << bits) {
            return Err(bad("cut short"));
        }
        let (scale, weights) = body.split_at(4);
        Ok(Self { classes, bits, scale: f32::from_le_bytes(scale.try_into().expect("four bytes")), weights: weights.iter().map(|b| *b as i8).collect() })
    }

    pub fn write(&self) -> Vec<u8> {
        let mut out = format!("{MAGIC} {} {}\n", self.bits, self.classes.join(",")).into_bytes();
        out.extend(self.scale.to_le_bytes());
        out.extend(self.weights.iter().map(|w| *w as u8));
        out
    }

    /// How much `word` alone speaks for `class` rather than for none. A concept says little; a
    /// word such as "purpose" or a misspelt "becuase" says a lot.
    pub fn pull(&self, word: &str, class: &str) -> f32 {
        let n = self.classes.len();
        let at = |c: &str| self.classes.iter().position(|x| x == c);
        let (Some(c), Some(none)) = (at(class), at(NONE)) else { return 0.0 };
        let f = features(word, self.bits);
        let sum: i32 = f.iter().map(|b| i32::from(self.weights[b * n + c]) - i32::from(self.weights[b * n + none])).sum();
        sum as f32 * self.scale / (f.len().max(1) as f32).sqrt()
    }

    pub fn guess(&self, line: &str) -> Guess {
        let n = self.classes.len();
        let f = features(line, self.bits);
        let mut sums = vec![0i32; n];
        for bucket in &f {
            for (s, w) in sums.iter_mut().zip(&self.weights[bucket * n..(bucket + 1) * n]) {
                *s += i32::from(*w);
            }
        }
        let norm = self.scale / (f.len().max(1) as f32).sqrt();
        let mut p: Vec<f32> = sums.iter().map(|s| *s as f32 * norm).collect();
        softmax(&mut p);
        let best = (0..n).max_by(|a, b| p[*a].total_cmp(&p[*b])).expect("classes");
        let next = (0..n).filter(|i| *i != best).map(|i| p[i]).fold(0.0, f32::max);
        Guess { class: self.classes[best].clone(), p: p[best], next }
    }
}

/// The classifier that comes with peesoML, read when first needed.
pub fn builtin() -> &'static Guesser {
    static SHIPPED: LazyLock<Guesser> = LazyLock::new(|| Guesser::read(include_bytes!("../../../data/understand/intents.bin")).expect("shipped with the program"));
    &SHIPPED
}

/// Trains on (class, line) pairs: stochastic gradient steps (AdaGrad) in an order fixed by
/// `seed`. Every line is also seen with one word left out, so no single word decides.
pub fn train(lines: &[(String, String)], bits: u32, epochs: usize, seed: u64) -> Guesser {
    let mut classes: Vec<String> = lines.iter().map(|l| l.0.clone()).collect();
    classes.sort();
    classes.dedup();
    let n = classes.len();
    let mut rng = seed | 1;
    let mut random = |below: usize| {
        rng ^= rng << 13;
        rng ^= rng >> 7;
        rng ^= rng << 17;
        (rng % below as u64) as usize
    };
    let mut data = Vec::with_capacity(lines.len() * 2);
    for (class, line) in lines {
        let y = classes.binary_search(class).expect("listed above");
        data.push((y, features(line, bits)));
        let mut w = words(line);
        if w.len() > 2 {
            w.remove(random(w.len()));
            data.push((y, features(&w.join(" "), bits)));
        }
    }
    let (mut weights, mut seen) = (vec![0f32; n << bits], vec![1e-3f32; n << bits]);
    for _ in 0..epochs {
        for i in (1..data.len()).rev() {
            data.swap(i, random(i + 1));
        }
        for (y, f) in &data {
            let x = 1.0 / (f.len().max(1) as f32).sqrt();
            let mut p = vec![0f32; n];
            for b in f {
                p.iter_mut().zip(&weights[b * n..]).for_each(|(s, w)| *s += w * x);
            }
            softmax(&mut p);
            p[*y] -= 1.0;
            for b in f {
                for (c, err) in p.iter().enumerate() {
                    let at = b * n + c;
                    let g = err * x + 1e-6 * weights[at];
                    seen[at] += g * g;
                    weights[at] -= 0.3 * g / seen[at].sqrt();
                }
            }
        }
    }
    Guesser::new(classes, bits, &weights)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn learns_saves_and_reads_back() {
        let mut lines = Vec::new();
        for x in ["bread", "lamp", "zorb", "kettle", "rope"] {
            lines.push(("used".to_string(), format!("what is {x} used for")));
            lines.push(("where".to_string(), format!("where can i find {x}")));
            lines.push((NONE.to_string(), format!("order {x} for me")));
        }
        let g = train(&lines, 12, 20, 7);
        assert_eq!(g.guess("what is a spoon used for").class, "used");
        let back = Guesser::read(&g.write()).unwrap();
        assert_eq!(back.guess("where is a spoon to find"), g.guess("where is a spoon to find"));
        assert!(Guesser::read(b"peeso-intents 1 12 a,b\nxx").is_err());
    }
}
