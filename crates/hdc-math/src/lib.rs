use core::ops::BitXor;

mod weighted;
pub use weighted::WeightedBundle;

/// 10,240-bit binary hypervector stored as 160 `u64` words (1,280 bytes),
/// 64-byte aligned for cache-line and SIMD efficiency.
#[repr(C, align(64))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HyperVector10k(pub [u64; 160]);

impl HyperVector10k {
    /// Number of 64-bit words in a `HyperVector10k`.
    pub const WORDS: usize = 160;
    /// Total number of bits (`160 * 64 = 10,240`).
    pub const BITS: usize = Self::WORDS * 64;
    /// Total byte size (`160 * 8 = 1,280`).
    pub const BYTES: usize = Self::WORDS * 8;

    /// Returns an all-zeros hypervector.
    #[inline]
    pub const fn zero() -> Self {
        Self([0u64; Self::WORDS])
    }

    /// Deterministically generates a pseudo-random hypervector from a 64-bit seed
    /// using SplitMix64 without any heap allocations.
    #[inline]
    pub fn from_seed(seed: u64) -> Self {
        let mut words = [0u64; Self::WORDS];
        let mut state = seed ^ 0x9E37_79B9_7F4A_7C15;
        for word in &mut words {
            state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
            let mut z = state;
            z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
            *word = z ^ (z >> 31);
        }
        Self(words)
    }

    /// Deterministically hashes a UTF-8 label via 64-bit FNV-1a and expands it
    /// into a `HyperVector10k`.
    #[inline]
    pub fn from_label(label: &str) -> Self {
        let mut hash = 0xCBF2_9CE4_8422_2325u64;
        for &byte in label.as_bytes() {
            hash ^= u64::from(byte);
            hash = hash.wrapping_mul(0x0100_0000_01B3);
        }
        Self::from_seed(hash)
    }

    /// Circularly permutes words and rotates bits within each word for positional
    /// or role encoding without heap allocation.
    #[inline]
    pub fn permute(&self, shift: usize) -> Self {
        if shift == 0 {
            return *self;
        }
        let word_shift = shift % Self::WORDS;
        let bit_shift = (shift % 63) as u32 + 1;
        let mut out = [0u64; Self::WORDS];
        for (i, slot) in out.iter_mut().enumerate() {
            let src = (i + Self::WORDS - word_shift) % Self::WORDS;
            *slot = self.0[src].rotate_left(bit_shift);
        }
        Self(out)
    }

    /// Bitwise bind operation (XOR). Binding is invertible: `a.bind(b).bind(b) == a`.
    #[inline]
    pub fn bind(&self, other: &Self) -> Self {
        let mut out = [0u64; Self::WORDS];
        for (i, slot) in out.iter_mut().enumerate() {
            *slot = self.0[i] ^ other.0[i];
        }
        Self(out)
    }

    /// Stack-only majority-vote bundling across a slice of hypervectors.
    /// Exact ties use a deterministic seeded tie-breaker vector.
    pub fn bundle(vectors: &[Self]) -> Self {
        if vectors.is_empty() {
            return Self::zero();
        }
        if vectors.len() == 1 {
            return vectors[0];
        }

        let n = vectors.len() as u32;
        let tie_breaker = Self::from_seed(0x9E37_79B9_7F4A_7C15);
        let mut out = [0u64; Self::WORDS];

        for word_idx in 0..Self::WORDS {
            let mut counts = [0u32; 64];
            for vec in vectors {
                let mut w = vec.0[word_idx];
                while w != 0 {
                    let bit = w.trailing_zeros() as usize;
                    counts[bit] += 1;
                    w &= w - 1;
                }
            }

            let mut res_word = 0u64;
            let tb_word = tie_breaker.0[word_idx];
            for (bit, &count) in counts.iter().enumerate() {
                let twice = count * 2;
                let bit_set = twice > n || (twice == n && ((tb_word >> bit) & 1) == 1);
                if bit_set {
                    res_word |= 1u64 << bit;
                }
            }
            out[word_idx] = res_word;
        }

        Self(out)
    }

    /// Counts matching bits via hardware-accelerated XNOR + `count_ones()`.
    #[inline]
    pub fn matching_bits(&self, other: &Self) -> u32 {
        let mut total = 0u32;
        for i in 0..Self::WORDS {
            total += (!(self.0[i] ^ other.0[i])).count_ones();
        }
        total
    }

    /// Computes normalized Hamming similarity in `0.0..=1.0` via XNOR + `count_ones()`.
    #[inline]
    pub fn similarity(&self, other: &Self) -> f32 {
        self.matching_bits(other) as f32 / (Self::BITS as f32)
    }
}

impl Default for HyperVector10k {
    #[inline]
    fn default() -> Self {
        Self::zero()
    }
}

impl BitXor for HyperVector10k {
    type Output = Self;

    #[inline]
    fn bitxor(self, rhs: Self) -> Self::Output {
        self.bind(&rhs)
    }
}

impl BitXor for &HyperVector10k {
    type Output = HyperVector10k;

    #[inline]
    fn bitxor(self, rhs: Self) -> Self::Output {
        self.bind(rhs)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_layout_and_dimensions() {
        assert_eq!(core::mem::size_of::<HyperVector10k>(), 1_280);
        assert_eq!(core::mem::align_of::<HyperVector10k>(), 64);
        assert_eq!(HyperVector10k::BITS, 10_240);
    }

    #[test]
    fn test_self_similarity_is_100_percent() {
        for seed in [0u64, 1, 42, 1337, u64::MAX] {
            let v = HyperVector10k::from_seed(seed);
            assert_eq!(v.matching_bits(&v), 10_240);
            assert!((v.similarity(&v) - 1.0).abs() < f32::EPSILON);
        }
        let labeled = HyperVector10k::from_label("peesoML");
        assert_eq!(labeled.matching_bits(&labeled), 10_240);
        assert!((labeled.similarity(&labeled) - 1.0).abs() < f32::EPSILON);
    }

    #[test]
    fn test_random_orthogonality_is_50_percent() {
        let count = 100usize;
        let vectors: Vec<HyperVector10k> = (0..count)
            .map(|i| HyperVector10k::from_seed((i as u64) + 1))
            .collect();

        let mut sim_sum = 0.0f64;
        let mut pairs = 0usize;
        for i in 0..count {
            for j in (i + 1)..count {
                let sim = vectors[i].similarity(&vectors[j]);
                assert!(
                    (0.47..=0.53).contains(&sim),
                    "pair ({i}, {j}) similarity {sim} outside [0.47, 0.53]"
                );
                sim_sum += f64::from(sim);
                pairs += 1;
            }
        }

        let mean_sim = sim_sum / (pairs as f64);
        assert!(
            (0.495..=0.505).contains(&mean_sim),
            "mean random similarity {mean_sim} not close to 0.500"
        );
    }

    #[test]
    fn test_bind_invertibility_and_orthogonality() {
        let a = HyperVector10k::from_label("concept_a");
        let b = HyperVector10k::from_label("role_b");
        let bound = a.bind(&b);
        assert_eq!(bound ^ b, a);
        assert_eq!(bound.bind(&b), a);
        let sim = bound.similarity(&a);
        assert!(
            (0.47..=0.53).contains(&sim),
            "bound vector similarity to component {sim} should be ~0.50"
        );
    }

    #[test]
    fn test_majority_vote_bundle() {
        let a = HyperVector10k::from_label("filter");
        let b = HyperVector10k::from_label("even");
        let c = HyperVector10k::from_label("list");
        let bundled = HyperVector10k::bundle(&[a, b, c]);

        assert!(bundled.similarity(&a) > 0.70);
        assert!(bundled.similarity(&b) > 0.70);
        assert!(bundled.similarity(&c) > 0.70);

        let unrelated = HyperVector10k::from_label("unrelated_concept");
        let sim_unrelated = bundled.similarity(&unrelated);
        assert!((0.47..=0.53).contains(&sim_unrelated));
    }
}
