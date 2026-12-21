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
3. `snn-kernel`: Implements Leaky Integrate-and-Fire (LIF) decay, tier promotion/eviction, and STDP updates. Must NEVER import UI, HTTP, or language parsers. Since 2026-12-19 the tiers are retired from storage and lookup (plain mmap is the official path; bench/2026-12-19-tiers); only the legacy `peeso-cli run` REPL answers through them. Its future role is salience (what to keep, replay and prune), not caching.
4. `codec-lang`: Translates external text/AST into `HyperVector10k` queries and realizes Hot concepts via declarative `.lang` rule packs.
5. `peeso-cli`: Thin CLI binary (`compile-base` and interactive REPL). Calls `codec-lang`, `storage-mmap`, and `snn-kernel` only through their public contracts; contains zero HDC bitwise math or raw pointer logic.
6. `wonder`: Reads public-domain books (Gutenberg offline catalog + official mirrors only) and learns concept sequences into a separate, deletable `wonder.hdc` overlay. Never stores book text, never writes `base.hdc` / `personal.hdc`, and uses no neural-net weights or gradient descent.
7. `answer`: Answers REPL questions with fixed rules from the base graph's typed edges and `personal.hdc`. Reads edges only (no vectors), never writes base images, never invents facts or sources; thresholds come from a dev list.
8. `wikidata`: Fetches a bounded IT subset of Wikidata through the Query Service (rate-limited, cached) and compiles the cache offline into a removable `wikidata.hdc`. Only its fetch step uses the network.
9. `online`: Reads single web pages on request (polite fetcher, robots.txt, trafilatura-rust behind `MainText`), extracts facts with fixed pattern rules and quarantines them in a removable `online.hdc` overlay. Never stores page text, never writes another image; peesoML works unchanged without it.
10. `watch`: The Watching phase. Learns which device readings come before a failure from a bounded, offline slice of a public dataset (first: Backblaze Drive Stats, SMART readings of a few drive models) as counted facts labelled "observed", credited to the dataset, in a removable `watch.hdc`. Tested on held-out whole devices against baselines. Fixed counting rules only: no neural network, no gradient descent; never writes another image.

11. `peeso-converse`: The conversational engine, the second system below. A small CPU recurrent network (GRU/LSTM or RWKV-style, attention over the input frame, a copy mechanism; no transformers) that turns a meaning frame (what the HDC memory decided) into a sentence. Depends on `answer`, `online`, `storage-mmap` and `content`; no HDC crate depends on it. Off by default; every sentence is checked against its frame and falls back to the templates. Built in gated phases from 2026-12-20 (Phase 1: the frame and the training pairs).
12. `content`: Content levels (general, profanity, adult-factual, sensitive), the 18+ confirmation record, accounts and devices, and their audit trail. No HDC, no network; `peeso-cli` and `peeso-converse` read it.

## Two-system design
peesoML has two systems with separate jobs. The first is the HDC memory; the second, the conversational engine (`peeso-converse`), is being built in gated phases (2026-12-20, jim's spec) and stays off by default until it passes its gate.

1. **HDC memory (fast, authoritative).** `hdc-math`, `storage-mmap`, `snn-kernel`, `codec-lang`, `wonder` and `answer`. Holds facts, concept associations, sources and confidence. It has the final say on what is true: any answer's facts and its source credit come from here.
2. **Neural phrasing network, the conversational engine (`peeso-converse`; small, CPU-only).** Learns phrasing only. Its only input is the meaning frame. It never stores facts or sources, is never consulted for truth or credit, never adds a fact, never removes a hedge and never writes a source: credit labels are put in by the system at markers. It never phrases "I don't know", careful replies on sensitive topics, credit lines, or audit and memory commands.

Rules that bind both systems:
- **Learning direction.** The network learns only from replays that the HDC memory selects during idle "dreaming". It never learns from live input (user queries, feedback or freshly read books).
- **Read-only shipped weights.** Shipped network weights are immutable, like `base.hdc`. Per-user learning goes into a separate, removable layer, like `personal.hdc`.
- **Separate files.** Each system and layer owns its own files, so any one can be rolled back or deleted without harming the others:

| Owner | Files | Writable at runtime | Safe to delete |
| :--- | :--- | :--- | :--- |
| HDC base | `base.hdc`, `lod_base.hdc`, `conceptnet.hdc` (+ `.lang`) | No | Rebuild with `peeso-cli compile-*` |
| HDC Wikidata | `wikidata.hdc` (+ `.names`, `.source`, `.edgecredits`), `wikidata_cache/` | No | Yes (rebuild with `peeso-cli compile-wikidata`) |
| HDC online | `online.hdc` (+ `.records`, `.names`, `.edgecredits`, `.source`) | Yes (`peeso-cli online read`, `memory`) | Yes |
| HDC personal | `personal.hdc` (+ `.lang`) | Yes (feedback) | Yes |
| HDC reading | `wonder.hdc`, its book registry and source-credit files, `wonder_data/` | Yes (`wonder`) | Yes |
| Network base (conversational engine) | shipped weights (Phase 2 on); training pairs are built with `converse-data` and kept outside the repo | No | Yes (answers use the templates) |
| Network personal (future) | per-user weight layer, replay queue | Yes (dreaming only) | Yes |

- **One-way dependency.** HDC crates never import the network. The network crate (`peeso-converse`) reads HDC outputs through public contracts, and writes only its own files.
- **No book text for the network either.** Replays are drawn from what the HDC memory holds (concept vectors, sequences, sources, counts), never from stored passages.
- **Phrasing sources (the only text the network may learn from):** sentences generated from the base graph (e.g. ConceptNet surface text and `.lang` realizations); Simple English Wikipedia (CC BY-SA, credited); Apache-licensed conversation data; and hand-written replies. Never book text.
- The "no neural-net weights / gradient descent" rule in `wonder` and the HDC crates stays in force; it scopes those crates, not the whole project.

## Coding & Verification Standards
- Keep every source file under **300 lines**.
- Every crate must include a `CONTRACT.md` defining Inputs, Outputs, and Forbidden Operations.
- No task is complete until `cargo test --workspace` passes with zero warnings.
