# `hdc-math` Crate Contract

## Inputs
- Deterministic `u64` seeds and `&str` seed labels.
- `&HyperVector10k` operands (`[u64; 160]`, 10,240 bits / 1,280 bytes).
- `&[HyperVector10k]` slices for majority-vote bundling.

## Outputs
- `HyperVector10k` values with 64-byte alignment (`#[repr(C, align(64))]`).
- Exact bit-match counts (`u32`) via XNOR + `count_ones()`.
- `simd::active_path()`: which hot-loop path runs on this CPU (`"avx2"` or `"baseline"`). Builds target a baseline CPU; AVX2 versions of `matching_bits` and `WeightedBundle::add` are picked at runtime and are bit-identical to the baseline.
- Normalized similarity scores (`f32` in `0.0..=1.0`).
- `WeightedBundle`: integer-weighted majority votes (inline 40 KiB counters) thresholded into a `HyperVector10k`; `sums`/`from_sums` save and restore the vote totals.

## Forbidden Operations
- **NO file I/O** (`std::fs`, `std::io`, paths, or sockets).
- **NO network or OS syscalls**.
- **NO heap allocations** (`Vec`, `Box`, `String`, `HashMap`, etc.) in `bind`, `similarity`, `matching_bits`, `from_seed`, `from_label`, `permute`, `bundle`, or `WeightedBundle` paths.
