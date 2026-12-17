//! Weighted majority bundling: each operand votes on every bit with an integer weight
//! (`+w` for a 1 bit, `-w` for a 0 bit; negative weights vote against). Used for
//! random-indexing propagation and IDF-weighted paragraph bundles.
//!
//! The 10,240 vote counters live inline in the struct (40 KiB, no heap allocation).

use crate::HyperVector10k;

/// Accumulates weighted votes and thresholds them into a `HyperVector10k`.
#[derive(Clone)]
pub struct WeightedBundle {
    sums: [i32; HyperVector10k::BITS],
    operands: u32,
}

impl Default for WeightedBundle {
    fn default() -> Self {
        Self::new()
    }
}

impl WeightedBundle {
    pub const fn new() -> Self {
        Self { sums: [0; HyperVector10k::BITS], operands: 0 }
    }

    /// Resets all votes.
    pub fn clear(&mut self) {
        self.sums = [0; HyperVector10k::BITS];
        self.operands = 0;
    }

    /// Rebuilds a bundle from saved vote totals (see [`sums`](Self::sums)).
    pub fn from_sums(sums: &[i32; HyperVector10k::BITS], operands: u32) -> Self {
        Self { sums: *sums, operands }
    }

    /// The running vote total of every bit, for saving a bundle that keeps learning.
    pub fn sums(&self) -> &[i32; HyperVector10k::BITS] {
        &self.sums
    }

    /// Number of non-zero-weight operands added since the last clear.
    pub fn operands(&self) -> u32 {
        self.operands
    }

    /// Adds `hv` with integer `weight` (saturating).
    pub fn add(&mut self, hv: &HyperVector10k, weight: i32) {
        if weight == 0 {
            return;
        }
        self.operands += 1;
        crate::simd::weighted_add(&mut self.sums, hv, weight);
    }

    /// Bits with a positive total are set; exact ties use the same deterministic tie-breaker
    /// as `HyperVector10k::bundle`.
    pub fn finish(&self) -> HyperVector10k {
        self.finish_with_tie_breaker(&HyperVector10k::from_seed(0x9E37_79B9_7F4A_7C15))
    }

    /// Like [`finish`](Self::finish), with exact ties taken from `tie_breaker`'s bits.
    pub fn finish_with_tie_breaker(&self, tie_breaker: &HyperVector10k) -> HyperVector10k {
        let mut out = [0u64; HyperVector10k::WORDS];
        for (w, slot) in out.iter_mut().enumerate() {
            let mut word = 0u64;
            for bit in 0..64 {
                let s = self.sums[w * 64 + bit];
                if s > 0 || (s == 0 && (tie_breaker.0[w] >> bit) & 1 == 1) {
                    word |= 1u64 << bit;
                }
            }
            *slot = word;
        }
        HyperVector10k(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn equal_weights_match_plain_bundle_and_weights_shift_the_result() {
        let v: Vec<HyperVector10k> = (0..3).map(HyperVector10k::from_seed).collect();
        let mut wb = WeightedBundle::new();
        for x in &v {
            wb.add(x, 1);
        }
        assert_eq!(wb.finish(), HyperVector10k::bundle(&v));

        wb.clear();
        wb.add(&v[0], 5);
        wb.add(&v[1], 1);
        wb.add(&v[2], 1);
        assert_eq!(wb.finish(), v[0], "a dominant weight wins every bit");

        wb.clear();
        wb.add(&v[0], 2);
        wb.add(&v[0], -1);
        assert_eq!(wb.finish(), v[0]);
        assert_eq!(wb.operands(), 2);
    }
}
