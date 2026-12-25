//! What one training epoch is made of (repo admin, 2026-12-21): ConceptNet surface sentences at most
//! a quarter of each epoch, Wikipedia and hand-written pairs seen more often, and no social
//! replies (greetings, thanks, goodbyes, sympathy, openers) until there are [`SOCIAL_MIN`] hand-written
//! ones: until then chat picks a hand-written line at random instead of asking the conversational engine.

use crate::Pair;
use crate::frame::ReplyType;
use crate::phrasing::Rng;

/// Most of an epoch that ConceptNet surface sentences may fill.
pub const SURFACE_SHARE: f64 = 0.25;

/// Hand-written social lines needed before the conversational engine phrases social replies.
pub const SOCIAL_MIN: usize = 300;

/// How many times a pair of each source is seen per epoch (surface is capped separately).
pub const WEIGHTS: [(&str, f64); 5] = [("graph", 1.0), ("simplewiki", 2.0), ("handwritten", 20.0), ("surface", 1.0), ("oasst", 1.0)];

pub fn social(reply: ReplyType) -> bool {
    matches!(reply, ReplyType::Greeting | ReplyType::Thanks | ReplyType::Farewell | ReplyType::Sympathy | ReplyType::Opener)
}

/// One source's place in the epoch.
#[derive(Clone, Debug, PartialEq)]
pub struct Share {
    pub source: String,
    pub pairs: usize,
    pub weight: f64,
    pub per_epoch: f64,
}

/// The epoch plan for a training set, given how many hand-written social lines exist.
pub fn plan(train: &[Pair], handwritten_social: usize) -> Vec<Share> {
    let use_social = handwritten_social >= SOCIAL_MIN;
    let mut shares: Vec<Share> = WEIGHTS
        .iter()
        .map(|(s, w)| {
            let n = train.iter().filter(|p| p.source == *s && (use_social || !social(p.frame.reply))).count();
            Share { source: s.to_string(), pairs: n, weight: *w, per_epoch: n as f64 * w }
        })
        .collect();
    let others: f64 = shares.iter().filter(|s| s.source != "surface").map(|s| s.per_epoch).sum();
    let cap = others * SURFACE_SHARE / (1.0 - SURFACE_SHARE);
    for s in shares.iter_mut().filter(|s| s.source == "surface") {
        s.per_epoch = s.per_epoch.min(cap);
        s.weight = if s.pairs == 0 { 0.0 } else { s.per_epoch / s.pairs as f64 };
    }
    shares
}

/// The pairs of one epoch, as indices into `train`, each source drawn by its weight (whole
/// repeats plus a chance for the fraction), in a shuffled order fixed by `seed`.
pub fn epoch(train: &[Pair], shares: &[Share], use_social: bool, seed: u64) -> Vec<usize> {
    let mut rng = Rng::new(seed);
    let mut out = Vec::new();
    for (i, p) in train.iter().enumerate() {
        if social(p.frame.reply) && !use_social {
            continue;
        }
        let w = shares.iter().find(|s| s.source == p.source).map_or(1.0, |s| s.weight);
        let mut times = w.floor() as usize;
        if (rng.step() % 1_000_000) as f64 / 1e6 < w.fract() {
            times += 1;
        }
        out.extend(std::iter::repeat_n(i, times));
    }
    for i in (1..out.len()).rev() {
        out.swap(i, rng.below(i + 1));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frame::Frame;

    fn pair(source: &str, reply: ReplyType) -> Pair {
        Pair { source: source.into(), licence: String::new(), attribution: None, frame: Frame::social(reply), text: "x".into(), template: None }
    }

    #[test]
    fn surface_is_capped_and_social_left_out() {
        let mut train: Vec<Pair> = (0..900).map(|_| pair("surface", ReplyType::Answer)).collect();
        train.extend((0..100).map(|_| pair("graph", ReplyType::Answer)));
        train.extend((0..10).map(|_| pair("handwritten", ReplyType::Answer)));
        train.extend((0..10).map(|_| pair("handwritten", ReplyType::Greeting)));
        let shares = plan(&train, 10);
        let e = epoch(&train, &shares, false, 1);
        let surface = e.iter().filter(|&&i| train[i].source == "surface").count() as f64;
        assert!((surface / e.len() as f64 - SURFACE_SHARE).abs() < 0.05, "{surface} of {}", e.len());
        assert!(e.iter().all(|&i| !social(train[i].frame.reply)));
        assert_eq!(e.iter().filter(|&&i| train[i].source == "handwritten").count(), 200);
    }
}
