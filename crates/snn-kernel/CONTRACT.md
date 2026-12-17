# `snn-kernel` Crate Contract

## Inputs
- Query `HyperVector10k` stimuli.
- Zero-copy `&HdcMmap` Cold storage views.
- LIF decay, threshold, STDP learning hyperparameters, and `--trace` logging flag.

## Outputs
- 3-tier memory state transitions: Cold (`.hdc` mmap) -> Warm (active nodes + plastic STDP overlay) -> Hot (`mlock`-pinned 64-slot × 1,280 B = 80 KB ring buffer).
- LIF membrane decay, spike events, and STDP weight updates (LTP/LTD) in the Warm overlay.
- Structured `--trace` execution logs.

## Forbidden Operations
- **NEVER import UI frameworks, HTTP/network libraries, or language parsers** (`codec-lang`).
- Must NEVER allocate or deserialize the Cold `.hdc` store into `Vec`/`HashMap`; query Cold storage only through zero-copy `&HdcMmap` slices.
