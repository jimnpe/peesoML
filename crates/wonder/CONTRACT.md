# `wonder` Crate Contract

`wonder` lets peesoML learn ideas from public-domain books by reading them, predicting the
next paragraph's concepts and learning from the miss. Part 1 is built in phases; this
contract grows with each phase.

## Inputs
- Project Gutenberg's offline catalogs: `pg_catalog.csv` (type, language, title, author)
  and `rdf-files.tar.bz2` (rights status, streamed once, never stored).
- Plain-text eBooks from an official Gutenberg mirror over HTTPS (rate-limited, one request
  at a time, fixed User-Agent) or from a local directory filled by `rsync` from one.
- Read-only Cold concept images (`base.hdc`, `conceptnet.hdc`, ...) mapped through
  `storage-mmap`, plus their optional `<image>.names` sidecars (exact concept names, used for
  exact matching and as the fuzzy vocabulary) and `<image>.lang` sidecars (fallback vocabulary).
- Optional `<image>.indexed.hdc` companions (same node order) for similarity-preserving vectors.
- CLI for `wonder why <concept>` and `wonder what <concept> <Relation>` (typed base-graph edges,
  `<image>.source` dataset credit).
- CLI flags for `wonder eval` (`--concepts`, repeatable `--indexed label=path`, `--per-book`, `--held-out-percent`, `--seed`).
- CLI flags for `wonder learn` (`--data-dir`, `--concepts`, `--held-out-percent`, `--dev-percent`,
  `--context`, `--top-k`, `--top-n`, `--decay`, `--memory-budget-mb`, `--checkpoint-books`, `--max-books`, `--seed`) and `wonder inspect-matching` (prints only).
- CLI flags for `wonder encode` (`--data-dir`, `--concepts` (repeatable), `--fuzzy-threshold`, `--limit`).
- `anti_cheat/pool.txt` (compiled in): books that fetch skips and learn refuses. CLI for
  `wonder anticheat-fetch` (pool ids only, into a scratch `--data-dir`) and
  `wonder anticheat-score` (`--concepts`, `--model-data` or `--train-encoded`, `--test-encoded`).
- CLI flags for `wonder fetch` (`--data-dir`, `--limit`, `--seed`, `--mirror`,
  `--local-mirror`, `--user-agent`, `--interval-secs`, `--refresh-catalog`).

## Outputs
- `wonder_data/catalog/`: the cached CSV catalog and the list of ids marked
  "Public domain in the USA." by the RDF catalog.
- `wonder_data/manifest.tsv`: append-only, fsynced, crash-safe record per book
  (id, status, paragraph and chapter counts, byte size, time, title, author, release date,
  rights). Metadata only.
- `wonder_data/spool/<id>.tsv`: transient paragraphs (with detected chapter) waiting for the
  encoder, which deletes each file once the book is encoded.
- `wonder_data/encoded/<id>.wenc`: per paragraph only its index, detected chapter and the
  bag of matched concept ids with counts (sorted by id, no word order, no text).
- Paragraph hypervectors: weighted majority bundle of the matched concepts' vectors (atomic or
  indexed), optionally plus each concept's strongest graph neighbours and IDF weights,
  computed on demand from the concept images.
- Relational answers listing only stored edges, each with dataset credit and evidence `read`.
- `wonder_data/eval_report.md`: same-chapter vs different-book similarity and nearest-neighbour
  accuracy, tune set vs held-out set, for every vector configuration.
  Also topic by catalog subject (different books, same vs different main subject heading).
- `wonder_data/wonder.hdc`: the Phase 3 neuron overlay, one node per neuron holding its
  thresholded transition memory; `wonder.hdc.neurons`: neuron centroids, concept routes and
  settings. Written through temp file + rename. Never `base.hdc` or `personal.hdc`.
- `wonder_data/transitions.bin`: the comparison arm (per-concept transition counts).
- `wonder_data/carry.tsv`: carryover weights chosen on the dev split, written before held-out scoring.
- `wonder_data/replay.bin`: bounded replay reservoir (concept bags + book/paragraph ids).
- `wonder_data/learn_log.tsv`, `learn_report.md`: neurons, splits, merges and peak memory per
  checkpoint; held-out similarity, recall@K and new-concept recall@K for the neurons, the counts
  arm and the baselines. `concept_errors.tsv`: per-concept prediction error.
- `wonder anticheat-score`: one JSON line per held-out paragraph (concept ids and similarity
  for the model, the counts arm and each baseline) on stdout; writes no file.

- FlyHash experiment (`flyhash`, off by default): `<dir>/words.flyproj`, `words.flyidx(.key)`,
  `vectors.flyproj`, `<name>.flyidx` — seeded projections and inverted indexes, only where
  `--flyhash-dir` / `--store` point. Derived from concept names and vectors; no text.

## Forbidden Operations
- **NEVER train on an anti-cheat pool book** (`anti_cheat/pool.txt`).
- **NEVER crawl gutenberg.org pages.** Only the offline catalog files and official mirrors.
- **NEVER keep book text** beyond the transient spool. Trained memory stores only concept
  vectors, counts and source ids (book number, paragraph index, chapter).
- **NEVER write `base.hdc`, `personal.hdc`** or any other existing `.hdc` image; all learning
  goes into the separate, deletable `wonder.hdc` overlay.
- **Training fails above its memory budget** (1 GB peak resident memory by default).
- **NO transformers, neural-net weights, LLMs or gradient descent.** Only HDC operations
  from `hdc-math` and the existing `snn-kernel` SNN/STDP code.
- Must NEVER duplicate HDC bit-level math or mmap layout logic owned by `hdc-math` and
  `storage-mmap`.
- No GPU, no unbounded thread pools: single-threaded fetching with per-book byte caps.
