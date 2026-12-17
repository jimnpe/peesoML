//! Runtime CPU dispatch. Builds target a portable baseline (x86-64-v2, or generic aarch64);
//! hot loops are compiled a second time with AVX2 enabled and picked at runtime when the CPU
//! has it. Both paths give bit-identical results.
//!
//! No heap allocation, I/O or syscalls: `is_x86_feature_detected!` reads a cached CPUID
//! result (one atomic load after the first call).

use crate::HyperVector10k;

/// Which code path the hot loops take on this CPU: `"avx2"` or `"baseline"`.
pub fn active_path() -> &'static str {
    if has_avx2() { "avx2" } else { "baseline" }
}

#[inline]
pub(crate) fn has_avx2() -> bool {
    #[cfg(target_arch = "x86_64")]
    {
        std::is_x86_feature_detected!("avx2")
    }
    #[cfg(not(target_arch = "x86_64"))]
    {
        false
    }
}

#[inline(always)]
fn matching_bits_body(a: &[u64; 160], b: &[u64; 160]) -> u32 {
    let mut total = 0u32;
    for i in 0..HyperVector10k::WORDS {
        total += (!(a[i] ^ b[i])).count_ones();
    }
    total
}

/// Baseline matching-bit count (always available; used by tests to check the fast path).
pub fn matching_bits_baseline(a: &HyperVector10k, b: &HyperVector10k) -> u32 {
    matching_bits_body(&a.0, &b.0)
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2,popcnt")]
fn matching_bits_avx2(a: &[u64; 160], b: &[u64; 160]) -> u32 {
    matching_bits_body(a, b)
}

#[inline]
pub(crate) fn matching_bits(a: &HyperVector10k, b: &HyperVector10k) -> u32 {
    #[cfg(target_arch = "x86_64")]
    if has_avx2() {
        // SAFETY: the CPU supports AVX2 (checked just above).
        return unsafe { matching_bits_avx2(&a.0, &b.0) };
    }
    matching_bits_body(&a.0, &b.0)
}

#[inline(always)]
fn weighted_add_body(sums: &mut [i32; HyperVector10k::BITS], words: &[u64; 160], weight: i32) {
    for (w, word) in words.iter().enumerate() {
        let chunk = &mut sums[w * 64..w * 64 + 64];
        for (bit, slot) in chunk.iter_mut().enumerate() {
            // +weight for a 1 bit, -weight for a 0 bit, without a branch.
            let one = ((word >> bit) & 1) as i32;
            let vote = weight * (2 * one - 1);
            *slot = slot.saturating_add(vote);
        }
    }
}

/// Baseline weighted vote (always available; used by tests to check the fast path).
pub fn weighted_add_baseline(sums: &mut [i32; HyperVector10k::BITS], hv: &HyperVector10k, weight: i32) {
    weighted_add_body(sums, &hv.0, weight);
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
fn weighted_add_avx2(sums: &mut [i32; HyperVector10k::BITS], words: &[u64; 160], weight: i32) {
    weighted_add_body(sums, words, weight);
}

#[inline]
pub(crate) fn weighted_add(sums: &mut [i32; HyperVector10k::BITS], hv: &HyperVector10k, weight: i32) {
    #[cfg(target_arch = "x86_64")]
    if has_avx2() {
        // SAFETY: the CPU supports AVX2 (checked just above).
        unsafe { weighted_add_avx2(sums, &hv.0, weight) };
        return;
    }
    weighted_add_body(sums, &hv.0, weight);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fast_paths_match_baseline() {
        for seed in 0..64u64 {
            let a = HyperVector10k::from_seed(seed);
            let b = HyperVector10k::from_seed(seed.wrapping_mul(31).wrapping_add(7));
            assert_eq!(matching_bits(&a, &b), matching_bits_baseline(&a, &b));
            let mut fast = [0i32; HyperVector10k::BITS];
            let mut slow = [0i32; HyperVector10k::BITS];
            for (hv, w) in [(&a, 3), (&b, -5), (&a, i32::MAX), (&b, 1)] {
                weighted_add(&mut fast, hv, w);
                weighted_add_baseline(&mut slow, hv, w);
            }
            assert_eq!(fast[..], slow[..]);
        }
        eprintln!("hdc-math dispatch path on this CPU: {}", active_path());
    }
}
