# peesoML — Architecture & Agent Invariants
> Private, brain-inspired local AI that learns your habits—zero subscriptions or harvesting.

## System Overview
peesoML is a deterministic, CPU-first, 3-tier memory and associative reasoning engine:
- **HOT (CPU L2/L3 Cache):** `mlock`-pinned ring buffer (64 slots × 1,280 B = 80 KB).
- **WARM (System RAM):** Memory-mapped active nodes + plastic STDP overlay.
- **COLD (NVMe Disk):** 4 KB-aligned `.hdc` binary image streamed via `mmap` + `madvise`.

## Strict Module Boundaries (NEVER VIOLATE)
1. `hdc-math`: Pure stateless functions on `HyperVector10k` (`[u64; 160]`). NO file I/O, NO heap allocations in similarity/bind paths.
2. `storage-mmap`: Owns `HdcSuperblock`, `HyperVector10k`, `NodeMeta`, and `SynapseEdge` (`#[repr(C)]`). Zero-copy `mmap` only; never deserialize into `Vec` or `HashMap`.
3. `snn-kernel`: Implements Leaky Integrate-and-Fire (LIF) decay, tier promotion/eviction, and STDP updates. Must NEVER import UI, HTTP, or language parsers.
4. `codec-lang`: Translates external text/AST into `HyperVector10k` queries and realizes Hot concepts via declarative `.lang` rule packs.
5. `peeso-cli`: Thin CLI binary (`compile-base` and interactive REPL). Calls `codec-lang`, `storage-mmap`, and `snn-kernel` only through their public contracts; contains zero HDC bitwise math or raw pointer logic.
6. `wonder`: Reads public-domain books (Gutenberg offline catalog + official mirrors only) and learns concept sequences into a separate, deletable `wonder.hdc` overlay. Never stores book text, never writes `base.hdc` / `personal.hdc`, and uses no neural-net weights or gradient descent.

## Coding & Verification Standards
- Keep every source file under **300 lines**.
- Every crate must include a `CONTRACT.md` defining Inputs, Outputs, and Forbidden Operations.
- No task is complete until `cargo test --workspace` passes with zero warnings.
