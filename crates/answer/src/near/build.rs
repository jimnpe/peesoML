//! Works out every word's nearest concepts. Comparing all pairs exactly would take hours, so
//! each word is first compared by 1,024-bit codes (the signs of random projections), and the
//! best of those by the vectors themselves, kept as bytes.

use std::io::{self, BufRead};
use std::path::Path;

use super::write;

const BITS: usize = 1024;
/// Candidates the codes pass on, per neighbour wanted.
const PASS: usize = 12;
/// Unit vectors as bytes: a component of 0.4 becomes 127. A vector with a larger one is
/// scaled down as a whole.
const SCALE: f32 = 317.5;

type Code = [u64; BITS / 64];

pub struct Built {
    pub words: usize,
    /// How many of them are concepts, so can be somebody's neighbour.
    pub concepts: usize,
}

fn random(seed: &mut u64) -> f32 {
    // Sum of uniform numbers: near enough to a normal distribution.
    (0..6)
        .map(|_| {
            *seed ^= *seed << 13;
            *seed ^= *seed >> 7;
            *seed ^= *seed << 17;
            (*seed >> 40) as f32 / (1u64 << 24) as f32 - 0.5
        })
        .sum()
}

fn each<T: Send, F: Fn(usize) -> T + Sync>(n: usize, threads: usize, f: F) -> Vec<T> {
    let step = n.div_ceil(threads.max(1)).max(1);
    let f = &f;
    std::thread::scope(|s| {
        let parts: Vec<_> = (0..n).step_by(step).map(|a| s.spawn(move || (a..(a + step).min(n)).map(f).collect::<Vec<T>>())).collect();
        parts.into_iter().flat_map(|p| p.join().expect("no panics")).collect()
    })
}

/// Reads word2vec text (`<count> <dims>`, then `word v1 v2 …`) and writes the `k` nearest words
/// of each that `concept` accepts.
pub fn build(vectors: impl BufRead, concept: impl Fn(&str) -> bool, out: &Path, k: usize, threads: usize) -> io::Result<Built> {
    let bad = |m: String| io::Error::new(io::ErrorKind::InvalidData, m);
    let mut lines = vectors.lines();
    let head = lines.next().ok_or_else(|| bad("empty file".into()))??;
    let dims: usize = head.split(' ').nth(1).and_then(|d| d.trim().parse().ok()).ok_or_else(|| bad("no size line".into()))?;
    let (mut words, mut bytes): (Vec<String>, Vec<i8>) = (Vec::new(), Vec::new());
    for line in lines {
        let line = line?;
        let mut f = line.split(' ');
        let word = f.next().unwrap_or("").replace('_', " ");
        let v: Vec<f32> = f.filter_map(|x| x.parse().ok()).collect();
        if v.len() != dims {
            return Err(bad(format!("{word}: {} numbers, not {dims}", v.len())));
        }
        let norm = v.iter().map(|x| x * x).sum::<f32>().sqrt().max(1e-9);
        let top = v.iter().fold(0f32, |m, x| m.max(x.abs())) / norm;
        let scale = SCALE.min(127.0 / top.max(1e-9)) / norm;
        bytes.extend(v.iter().map(|x| (x * scale).round() as i8));
        words.push(word);
    }
    let row = |i: usize| &bytes[i * dims..(i + 1) * dims];
    let n = words.len();
    let mut mean = vec![0f32; dims];
    (0..n).for_each(|i| mean.iter_mut().zip(row(i)).for_each(|(m, x)| *m += f32::from(*x) / n as f32));
    let mut seed = 20_261_227;
    let planes: Vec<f32> = (0..BITS * dims).map(|_| random(&mut seed)).collect();
    let codes: Vec<Code> = each(n, threads, |i| {
        let v: Vec<f32> = row(i).iter().zip(&mean).map(|(x, m)| f32::from(*x) - m).collect();
        let mut code = [0u64; BITS / 64];
        for (b, plane) in planes.chunks_exact(dims).enumerate() {
            let dot: f32 = plane.iter().zip(&v).map(|(a, b)| a * b).sum();
            code[b / 64] |= u64::from(dot > 0.0) << (b % 64);
        }
        code
    });
    let mut order: Vec<u32> = (0..n as u32).collect();
    order.sort_by(|a, b| words[*a as usize].cmp(&words[*b as usize]));
    let mut place = vec![0u32; n];
    order.iter().enumerate().for_each(|(i, w)| place[*w as usize] = i as u32);
    let concepts: Vec<u32> = (0..n as u32).filter(|i| concept(&words[*i as usize])).collect();
    let packed: Vec<Code> = concepts.iter().map(|i| codes[*i as usize]).collect();
    let near = each(n, threads, |i| {
        let me = order[i] as usize;
        let far = |c: &Code| c.iter().zip(&codes[me]).map(|(a, b)| (a ^ b).count_ones()).sum::<u32>();
        // How many concepts lie at each distance tells where to cut.
        let away: Vec<u16> = packed.iter().map(|c| far(c) as u16).collect();
        let mut counts = [0usize; BITS + 1];
        away.iter().for_each(|d| counts[*d as usize] += 1);
        let mut seen = 0;
        let cut = counts.iter().position(|c| { seen += c; seen > k * PASS }).unwrap_or(BITS) as u16;
        let length = |v: &[i8]| v.iter().map(|x| f32::from(*x) * f32::from(*x)).sum::<f32>().sqrt().max(1e-9);
        let mut best: Vec<(u32, f32)> = away
            .iter()
            .zip(&concepts)
            .filter(|(d, c)| **d <= cut && **c as usize != me)
            .map(|(_, c)| {
                let v = row(*c as usize);
                let dot: i32 = v.iter().zip(row(me)).map(|(a, b)| i32::from(*a) * i32::from(*b)).sum();
                (place[*c as usize], dot as f32 / (length(v) * length(row(me))))
            })
            .collect();
        best.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
        best.truncate(k);
        best
    });
    let sorted: Vec<&str> = order.iter().map(|i| words[*i as usize].as_str()).collect();
    write(out, &sorted, &near, k)?;
    Ok(Built { words: n, concepts: concepts.len() })
}
