# Decisions

One line per decision: `date — decision — why`. Entries marked **(inferred)** were read from ARCHITECTURE.md, the code or the git history rather than stated as a decision; check them.
Don't reopen a logged decision unless new evidence comes up, and say what the evidence is.

- 2026-12-17 — Memory is CPU-first and three-tiered: Hot pinned ring (64 × 1,280 B), Warm mmap'd active nodes plus a plastic STDP overlay, Cold 4 KB-aligned `.hdc` image — **(inferred)** — runs on low-end machines without a GPU and keeps RAM small.
- 2026-12-17 — Concepts are 10,240-bit hypervectors (`[u64; 160]`); bind = XOR, bundle = majority, permute = rotate, similarity = Hamming — **(inferred)** — cheap, deterministic CPU operations.
- 2026-12-17 — `.hdc` images are read zero-copy through mmap and never deserialized into heap collections — **(inferred)** — large graphs load instantly with little RAM.
- 2026-12-17 — Strict crate boundaries (`hdc-math`, `storage-mmap`, `snn-kernel`, `codec-lang`, `peeso-cli`, `wonder`), each with a CONTRACT.md; files under 300 lines; work is done only when `cargo test --workspace` passes with zero warnings — **(inferred)** — keeps each part small, reviewable and replaceable.
- 2026-12-17 — ConceptNet 5.7 is compiled by a streaming compiler into its own read-only image, with a `.source` sidecar crediting it (CC BY-SA 4.0) — **(inferred)** — large dumps fit in low RAM, and the licence requires credit.
- 2026-12-17 — Unknown words fall back to fuzzy trigram matching against the vocabulary, threshold 0.70 — **(inferred)** — typos and inflections still find their concept without guessing at strangers.
- 2026-12-17 — Two-system design: fast HDC memory (authoritative for facts, sources and confidence) plus a slow, small CPU neural learner for phrasing only, joined by dreaming (idle replays the HDC memory selects) — the network can never become the source of truth, and its layers stay removable.
- 2026-12-17 — The "no neural-net weights / gradient descent" rule scopes `wonder` and the HDC crates, not the whole project — networks get their own crates that depend on HDC one way only.
- 2026-12-17 — The future network's phrasing comes from sentences generated from the base graph, Simple English Wikipedia (CC BY-SA, credited), Apache-licensed conversation data and hand-written replies, never from book text — keeps book text out of every learned layer and respects licences.
- 2026-12-17 — `wonder` learns concepts from public-domain books and never copies their text: only concept bags, counts and source IDs (book, paragraph) are kept, and the transient spool is deleted after encoding — the trained memory must not be able to reproduce passages.
- 2026-12-17 — `wonder` uses Gutenberg's offline catalog and an official mirror (default gutenberg.pglaf.org, 2 s between requests); rights come from the RDF dump because the CSV has no rights column — **(inferred)** — follows Gutenberg's rules against crawling, and only public-domain-in-the-USA books are read.
- 2026-12-17 — `wonder` learns only into its own deletable `wonder.hdc` overlay and never writes `base.hdc` or `personal.hdc` — removing it can't harm anything else.
- 2026-12-17 — `wonder` is built in gated phases (fetch, encode, sequence prediction, daemon), stopping for review after each — keeps direction checkable.
- 2026-12-17 — Part 1 of `wonder` has no curiosity reward and reads books in a fixed shuffled order — isolates prediction quality first.
- 2026-12-17 — Curiosity rewards learning progress, not raw surprise, and waits until prediction beats the baselines — raw surprise rewards noise; progress needs a working predictor to measure.
- 2026-12-17 — Source credit keeps the top 5 sources per idea, decaying with the association, and names a source only when it holds at least 60% — bounded memory per concept, honest wording, never a guessed source.
- 2026-12-17 — A bounded replay reservoir is part of Phase 3 — gives dreaming something to replay later without storing text.
- 2026-12-17 — Relation ids are stored in the spare edge byte (format v2; bit 0 stays the plastic flag; v1 files read as untyped). Similarity uses unbound neighbours with a per-relation weight table; "why"/"what" queries use role-bound edges — similarity and relations don't blur into each other.
- 2026-12-17 — Relation membership in `what`/`why` comes from the stored relation id; the role-bound HDC probe only ranks — **(inferred)** — on the real graph the probe broke down above about 64 edges per concept.
- 2026-12-17 — `wonder why` follows Causes and HasPrerequisite backward up to 2 hops, credits each edge to its dataset and labels it "read" — honest about how it knows.
- 2026-12-17 — AtLocation was added to the ConceptNet compiler — real cost was small (+0.9% image size, same compile time).
- 2026-12-17 — Evaluations hold out books by id hash, tune on the rest and report against chance/baselines — **(inferred)** — avoids picking settings on the test set.
- 2026-12-17 — Phase 2.5: random indexing gave no gain over atomic vectors (held-out NN accuracy 0.29–0.31 for all three setups); IDF helped (+0.05–0.07). Decision: atomic vectors plus IDF, then go to Phase 3 — the simpler setup did as well.
- 2026-12-17 — Builds are portable (x86-64-v2 / aarch64 baseline) with runtime CPU feature detection for faster paths — `target-cpu=native` binaries crashed when moved to another CPU, and low-end machines must run them.
- 2026-12-17 — Affect is a small set of global modulators, built after dreaming — keeps it simple, inspectable and switchable.
- 2026-12-17 — License: AGPL-3.0 (full text in LICENSE) — modified versions, including ones shipped on partner hardware, must share their source.
- 2026-12-17 — Installation: distributed as a bootable appliance image that hardware partners can flash; Rust and the terminal are for developers only — end users never build or configure anything.
- 2026-12-17 — Encryption at rest: full-disk encryption (LUKS) set up on first boot, with the key sealed to the device's TPM. Individual brain files are not encrypted; public base files don't need encrypting; personal data always is — per-file encryption would break memory-mapping, and disk encryption covers personal data without it.
- 2026-12-17 — Encryption in transit: every device-to-device link is encrypted, including on the home network, starting with WireGuard — the home network is not trusted.
- 2026-12-17 — Concept matching goes by exact name (`<image>.names`, written by the ConceptNet compiler), never by phrase-vector equality — phrase vectors coincide for different names ("men" = "x men" = "men's", "head" = "head to head"), which caused wrong matches.
- 2026-12-17 — Matching rules: multiword concepts only on the whole phrase; single words only to single-word concepts; mid-sentence capitalized words with no exact concept are name tokens (kept out of topic vectors); lemmatizer before fuzzy; fuzzy needs ≥ 0.85, same first letter, and no added or dropped negating prefix; archaic stopwords — the matching check showed a high match rate with many wrong matches; precision on 20 held-out paragraphs went 0.912 → 0.986.
- 2026-12-17 — Paragraph filter: skip paragraphs with fewer than 8 content words, captions, title/author lines, verse-numbered lines, front and back matter — they carry no prose and add noise.
- 2026-12-17 — Measure matching by precision on hand-marked matches, not by match rate — a high match rate hid wrong matches.
- 2026-12-17 — "Repeat the previous paragraph" is the official bar for next-paragraph prediction, reported with random and most-frequent baselines, recall@10 and footprint — it is the strongest simple baseline.
