# peesoML

> **Private, brain-inspired local AI that learns your habits—zero subscriptions or harvesting.**

**peesoML** is a deterministic, CPU-first, 3-tier hyperdimensional memory and spiking associative reasoning engine written in Rust. Instead of relying on massive cloud-hosted neural weights, GPU clusters, or opaque vector databases, peesoML stores knowledge as 10,240-bit binary hypervectors inside 4 KB-aligned memory-mapped images (`.hdc`) and reasons over them with a Leaky Integrate-and-Fire (LIF) spiking neural network equipped with online Spike-Timing-Dependent Plasticity (STDP).

---

## Intended Goal

Modern AI assistants typically force a trade-off between capability and privacy: either send your queries and habits to subscription cloud APIs, or dedicate gigabytes of VRAM to static local weights that never adapt to how *you* actually work.

peesoML is built around three core goals:

1. **100% Local, Private, and Subscription-Free:** Everything—knowledge compilation, associative recall, habit learning, and output realization—executes deterministically on your local CPU with zero network calls or telemetry.
2. **Hardware-Friendly, Zero-Copy Execution:** Rather than loading billions of parameters into RAM, peesoML maps immutable Cold knowledge graphs directly from NVMe/SSD storage via `mmap` + `madvise` (`MADV_WILLNEED`), filters active concepts in System RAM (Warm), and pins the 64 hottest active concepts in an **80 KiB** `mlock`-pinned ring buffer sized for CPU L2/L3 cache.
3. **Lifelong Habit Learning Without Catastrophic Forgetting:** Your foundational common-sense and Linked Open Data graphs remain **read-only and frozen** (`ReadOnlyBase`, `plasticity_flags = 0`). Your personal preferences, corrections, and shortcuts live in a separate plastic overlay (`personal.hdc`) shaped interactively by `1` (positive dopamine LTP reward) and `0` (negative LTD penalty + eviction) feedback.

---

## How peesoML Works

At runtime, every query flows through four deterministic stages across five strictly isolated crates:

```mermaid
flowchart TD
    Input["User Query or URI"] --> Codec["codec-lang: Encode Query to HyperVector10k"]
    Codec --> ColdBase["Cold Base Graph: common_sense.hdc via mmap"]
    Codec --> ColdLod["Cold LOD Graph: lod_base.hdc via mmap"]
    Codec --> Personal["Personal Plastic Bridges: personal.hdc"]
    ColdBase --> Stim["snn-kernel: XNOR + POPCNT Similarity Scan"]
    ColdLod --> Stim
    Personal --> Stim
    Stim --> Warm["Warm Tier: LIF Membrane Potentials + STDP Overlay"]
    Warm -->|"Potential >= 1.0 Spike"| Hot["Hot Tier: 80 KiB mlock Ring Buffer (64 slots)"]
    Warm -->|"Multi-hop SynapseEdge Propagation"| Warm
    Hot --> Realize["codec-lang: Realize Output via .lang Rules"]
    Realize --> Output["Terminal Response"]
    Output -->|"Feedback 1 (Thumbs Up)"| LTP["Reward LTP: Strengthen/Wire personal.hdc Bridge"]
    Output -->|"Feedback 0 (Thumbs Down)"| LTD["Penalty LTD: Depress Bridge & Evict to Cold"]
    LTP --> Personal
    LTD --> Personal
```

### 1. Hyperdimensional Computing Core (`hdc-math`)

All concepts, entities, and queries are represented as **`HyperVector10k`**: a 64-byte-aligned `[u64; 160]` bit array (`10,240` bits = `1,280` bytes). Because random 10,240-bit vectors sit near 50% Hamming similarity (~5,120 matching bits), millions of distinct concepts are nearly orthogonal in high-dimensional space.

`hdc-math` provides pure, stateless, zero-allocation primitives:
- **Deterministic Generation (`from_seed`, `from_label`):** Expands a 64-bit seed (or FNV-1a hashed UTF-8 label) into 160 `u64` words via SplitMix64.
- **Bind (`bind` / `^`):** Word-wise XOR (`a ^ b`), creating an invertible associative binding (`a.bind(b).bind(b) == a`) orthogonal to both operands.
- **Permute (`permute`):** Circular word and bit rotation used to distinguish structural roles (for example, separating a triple's `cause` node from its `effect` node).
- **Bundle (`bundle`):** Stack-only (`[0u32; 64]` counters, zero heap allocations) majority-vote superposition across slices of hypervectors with a deterministic tie-breaker.
- **Hardware-Accelerated Similarity (`matching_bits`, `similarity`):** Computes `(!(a[i] ^ b[i])).count_ones()` across all 160 words—compiled for a portable baseline (x86-64-v2 with `POPCNT`, or generic aarch64), with an AVX2 path picked at runtime when the CPU has it (`hdc_math::simd`).

### 2. Three-Tier Memory Architecture (`storage-mmap` & `snn-kernel`)

peesoML organizes memory like a tiered cache hierarchy so large Cold graphs can reside on disk without deserializing into heap `Vec` or `HashMap` tables:

| Tier | Backing Store | Capacity / Layout | Purpose |
| :--- | :--- | :--- | :--- |
| **HOT** | CPU L2/L3 Cache (`HotRingBuffer`) | 64 slots × 1,280 B = **80 KiB**, `libc::mlock`-pinned | Holds the most recently spiked active concepts for instant recall and realization. |
| **WARM** | System RAM (`WarmOverlay`) | Dynamic active `WarmNode`s, `PlasticSynapse`s, and `PlasticBridge`s | Integrates incoming current, applies LIF decay, runs STDP updates, and saves personal feedback. |
| **COLD** | NVMe/SSD Disk (`HdcMmap`) | 4 KB page-aligned `.hdc` binary image via `mmap` + `madvise` | Zero-copy read-only storage for `common_sense.hdc` and `lod_base.hdc`. |

#### Binary `.hdc` File Layout (`storage-mmap`)
Every `.hdc` file uses `#[repr(C)]` POD records validated at compile time with `const` size/alignment assertions:
- **`HdcSuperblock` (`#[repr(C, align(4096))]`, 4,096 B):** Magic bytes `"PEESOHDC"`, format version `1`, superblock flags (`ReadOnlyBase = 1`, `PersonalOverlay = 2`), node/edge counts, 64-byte-aligned section offsets, page-aligned total size, and FNV-1a checksum.
- **`HyperVector10k` (`#[repr(C, align(64))]`, 1,280 B/node):** Contiguous array of 10,240-bit concept vectors.
- **`NodeMeta` (`#[repr(C, align(32))]`, 32 B/node):** `concept_id`, outgoing edge slice `(edge_start, edge_len)`, `flags` (`ReadOnlyBase` / `PlasticPersonal`), `base_potential`, `base_salience_q16` (`RESTING_SALIENCE_Q16 = 6_554`, ~0.10 resting floor), `plasticity_flags`, `tag`, and `last_spike_tick`.
- **`SynapseEdge` (`#[repr(C, align(8))]`, 8 B/edge):** `target_idx`, signed Q15 weight (`weight_q15: i16`, enabling both excitatory `+` and inhibitory `-` edges), `delay_ticks`, and `plasticity_flags`.

### 3. LIF Spiking Dynamics & Interactive STDP (`snn-kernel`)

Each query advances the Leaky Integrate-and-Fire (LIF) kernel (`SnnKernel`) through a deterministic sequence:

1. **Cold Resonance Scan (`stimulate`):** Computes `query.similarity(vec)` directly against the `mmap`-backed Cold hypervectors. Any node meeting `cold_match_threshold` (`0.65`) is promoted to Warm with `potential += sim * 1.5`, and its Cold `SynapseEdge` links are staged into Warm.
2. **Personal Bridge Injection (`apply_personal_bridges_multi`):** Compares `query` against learned `PlasticBridge` entries loaded from `personal.hdc`. Matching bridges add `sim * weight` (positive for rewarded habits, negative for penalized misfires) to the target node's Warm/Hot potential.
3. **Membrane Decay & Spike Firing (`tick_multi`):**
   - Applies exponential decay (`decay_factor = 0.85`) to Hot and Warm potentials.
   - Any Warm node with `potential >= firing_threshold` (`1.0`) fires a spike: its Warm potential resets to `reset_potential` (`0.1`), it is promoted into the 80 KiB `HotRingBuffer` (evicting the oldest ring slot once all 64 slots fill), and it propagates weighted current (`weight.max(0.0) * synaptic_gain`) to connected neighbors.
   - In multi-graph mode (with `--lod`), `synaptic_gain` is `1.5` and up to two additional propagation ticks advance so cross-domain links (such as `rdfs:label` or `owl:sameAs`) fire into Hot.
4. **Temporal STDP Learning (`apply_stdp_for_spike`):** When connected nodes spike within `stdp_window` (`5` ticks), causal pre-before-post spikes trigger **LTP** (`+0.15`, capped at `2.0`), while anti-causal post-before-pre spikes trigger **LTD** (`-0.10`, floored at `-1.0`).
5. **Interactive Dopamine / Penalty Feedback (`reward_ltp` & `penalize_ltd`):**
   - **`1` (Thumbs Up / Positive):** Fires a dopamine LTP reward spike, creating (`+0.50`) or strengthening (`+0.45`, up to `2.0`) a `PlasticBridge` from the query hypervector to the active Hot concept and saving it to `personal.hdc`.
   - **`0` (Thumbs Down / Negative):** Fires an LTD penalty (`-0.85`, down to `-1.5`), immediately evicts the misfired concept from `HotRingBuffer` and `WarmOverlay` back to Cold, and saves the inhibitory bridge to `personal.hdc` so subsequent similar queries stay below firing threshold.

### 4. Language Encoding & Realization (`codec-lang`)

`codec-lang` bridges human language, URIs, and target outputs without hardcoding logic inside the SNN kernel:
- **Declarative `.lang` Rule Packs (`LangRulePack`):** Maps surface words across languages (e.g., Spanish `"filtrar" -> "filter"`, `"pares" -> "even"`, `"lista" -> "list"`) to canonical concept tokens, bundles them into query hypervectors, and realizes the highest-scoring Hot concept into target snippets (Python, CLI text, etc.).
- **URI Passthrough:** Queries beginning with `http://`, `https://`, or `urn:` map deterministically to `HyperVector10k::from_label(uri)`.
- **4-Layer Common-Sense Seed (`data/common_sense_seed.toml`):** Ships **44 practical seed triples** (88 frozen `ReadOnlyBase` nodes) spanning:
  - **Layer 1 — Physics & Cause-Effect (12 triples):** e.g., `full_disk -> system_freeze`, `high_cpu_load -> thermal_throttling`, `microwave_24ghz -> wifi_drop`, `ram_exhaustion -> oom_killer_invocation`.
  - **Layer 2 — Structural Analogy Shapes (11 triples):** e.g., `unbounded_queue -> backpressure_rate_limit`, `resource_leak -> periodic_reclaim`, `thundering_herd -> jittered_exponential_backoff`.
  - **Layer 3 — Computing & NAS Idioms (11 triples):** e.g., `docker_log_overflow -> logrotate_max_size`, `nvme_io_saturation -> ionice_bwlimit`, `zfs_arc_memory_pressure -> arc_max_tuning`.
  - **Layer 4 — Intent Rules (10 triples):** Maps casual triage questions (`why slow`, `clean up`, `wifi flaky`, `running hot`, `out of memory`, etc.) to diagnostic concepts.

### 5. Streaming Linked Open Data Compiler (`peeso-cli compile-lod`)

`compile-lod` streams large N-Triples (`.nt`) and Turtle (`.ttl`) knowledge dumps directly into a 4 KB-aligned `ReadOnlyBase` `.hdc` image using constant-memory `BufRead` line buffering (zero full-file heap loads):
- **Catalog Hygiene (`catalog.rs`):** Streams `lod-data.json` and automatically filters out any dataset marked `"domain": "user-generated"`.
- **Bounded Deduplication (`lod.rs`):** Interns entity URIs via a deterministic 64-bit FNV-1a hash (`u64 -> u32`) strictly capped by `--max-nodes`.
- **Signed Ontology Edges:** Maps `rdf:type` (`+0.75`), `rdfs:subClassOf` (`+0.75`), `skos:broader` (`+0.75`), bidirectional `owl:sameAs` (`+1.00`), bidirectional `rdfs:label` (`+0.80` linked to a bundled label node + companion `.hdc.lang` pack), and inhibitory `owl:disjointWith` / `owl:differentFrom` (`-0.75`).
- Includes bootstrap W3C schemas in [`lod_bootstrap/`](lod_bootstrap/lod-data.json) (`rdf.ttl`, `rdfs.ttl`, `owl.ttl`).

### 6. Streaming ConceptNet 5.7 Compiler (`peeso-cli compile-conceptnet`)

`compile-conceptnet` streams the ConceptNet 5.7 assertions dump (`.csv.gz` is gunzipped on the fly with `flate2`, so the multi-GB TSV never touches disk) through a single reused `String` line buffer:
- **Filters:** keeps assertions whose start and end nodes are both `/c/{--lang}/...`, whose `meta_json` weight is `>= --min-weight`, and whose relation is one of `Causes`, `UsedFor`, `IsA`, `PartOf`, `HasProperty`, `CapableOf`, `HasPrerequisite`, `MotivatedByGoal`, `RelatedTo`, `Synonym`, `Antonym`, `DistinctFrom`.
- **Signed synapses:** excitatory relations get `weight_q15 = +0.1 × assertion weight` (saturating at weight 10), so typical assertions prime neighbours below threshold rather than flooding Hot; `Antonym` and `DistinctFrom` get the negated (inhibitory) weight. Symmetric relations (`RelatedTo`, `Synonym`, `Antonym`, `DistinctFrom`) are wired both ways; parallel edges keep the strongest.
- **Phrase vectors:** URIs are normalized (`/c/en/bank_card/n` → `bank card`, senses merged) and encoded with `codec_lang::encode_phrase_with_ngrams` (whole words bundled with overlapping 3-character n-grams).
- **Outputs:** `conceptnet.hdc` (`ReadOnlyBase`, `plasticity_flags = 0`, capped by `--max-nodes`) plus the `conceptnet.hdc.lang` sidecar: identity `bind` lines for every word and one `realize` line per concept, using the assertion's `surfaceText` when present.

### 7. Reading Public-Domain Books (`wonder`, in progress)

`wonder` teaches peesoML ideas from Project Gutenberg books. It stores no book text: only
concept vectors, counts and source ids end up in its own deletable `wonder.hdc` overlay.

**Phase 1, `wonder fetch`**, builds a local corpus:

```bash
# Fetch 50 English public-domain books in a fixed shuffled order (resumable)
cargo run --release -p wonder -- fetch --data-dir wonder_data --limit 50
```

- Uses only Gutenberg's offline catalogs (`pg_catalog.csv` for type, language, title and
  author; `rdf-files.tar.bz2`, streamed once, for the "Public domain in the USA." rights
  status) and an official mirror (`--mirror`, default `https://gutenberg.pglaf.org/`). It never
  crawls gutenberg.org pages. Requests go one at a time, at least 2 s apart, with a clear
  User-Agent (`--user-agent` to add your contact details).
- To avoid HTTP entirely, `rsync` from an official mirror and point at the copy:
  `rsync -av --include='*/' --include='*.txt' --exclude='*' gutenberg.pglaf.org::gutenberg ./gutenberg`
  then `wonder fetch --local-mirror ./gutenberg`.
- Strips the Gutenberg header, footer, license and transcriber credits (modern, 2000s and
  1990s "small print" styles), splits paragraphs, and notes chapter headings for later
  source credit.
- `wonder_data/manifest.tsv` records every book's outcome (`fetched`, `missing`, `rejected`,
  or `failed`, which is retried). Re-running skips everything already done. Paragraphs wait
  in `wonder_data/spool/` only until the encoder reads them, then are deleted.

**Phase 2, `wonder encode`**, turns paragraphs into concepts and deletes the text:

```bash
cargo run --release -p wonder -- encode --data-dir wonder_data --concepts conceptnet.hdc --concepts common_sense.hdc
```

- Paragraphs with no prose are skipped and never stored: fewer than 8 content words,
  illustration captions, title and author lines, verse-numbered lines, and front or back
  matter (contents, indexes, transcriber and production notes).
- Content words (stopwords, including archaic ones like "whilst" and "hath", and punctuation
  split them into runs) are matched longest-first. A 3- or 2-word concept matches only when its
  whole name is in the text, and a single word matches only a single-word concept, by exact name
  from the image's `<image>.names` sidecar (phrase vectors are a similarity code: "men", "x men"
  and "men's" share one, so they are never used as keys). A word with no exact concept is, in
  order: a **name token** if capitalized mid-sentence (reported, kept out of the concept bag,
  never fuzzy-matched); a dictionary form from the lemmatizer (irregular table such as
  began → begin, then -s/-es/-ies/-ed/-ing/-ly rules); or a strict fuzzy match (trigram
  similarity at least 0.85, same first letter, no added or dropped un-/in-/im-/dis-/non-).
  On 20 held-out paragraphs, hand-marked precision went from 0.912 to 0.986.
- Each paragraph keeps only its index, chapter and concept bag in
  `wonder_data/encoded/<id>.wenc`. Its hypervector bundles those concepts' vectors plus each
  concept's 3 strongest excitatory graph neighbours (one hop of spreading activation, so
  "fish" and "crab" paragraphs meet at "sea"). On the real ConceptNet 5.7 image (153k nodes) and
  nine hand-written test paragraphs on three topics, same-topic pairs averaged 0.524 Hamming
  similarity against 0.509 across topics, and 7 of 9 paragraphs' nearest neighbour shared
  their topic. Without the neighbours it was 0.508 against 0.506 (3 of 9): a weak signal either way.
  The spool file is deleted and the manifest marks the book `encoded`.
- Concept images are memory-mapped read-only and never written.

**Phase 2.5, similarity-preserving vectors and evaluation.** Atomic concept vectors are random
IDs, so "fish" and "crab" look unrelated. `compile-conceptnet` now also writes
`conceptnet.indexed.hdc` by random indexing: each concept's ID is bundled with its graph
neighbours' vectors (weighted by edge strength) for `--index-rounds` rounds (default 2), with
`--index-self-weight` and `--index-neighbour-weight` (default 1 and 1). `peeso-cli
index-concepts --input <image> --out <image.indexed.hdc>` does the same for an existing image.
The atomic image is unchanged and still used for exact phrase lookup and the REPL.

```bash
# Nonfiction only (no Library of Congress "P" class), then encode against two graphs and compare
cargo run --release -p wonder -- fetch --nonfiction --limit 60
cargo run --release -p wonder -- encode --concepts cn_noloc.hdc --preview-into wonder_data/encoded_noloc
cargo run --release -p wonder -- encode --concepts cn_loc.hdc
cargo run --release -p wonder -- eval \
  --family name=noloc-atomic,concepts=cn_noloc.hdc,encoded=wonder_data/encoded_noloc \
  --family name=noloc-indexed,concepts=cn_noloc.hdc,indexed=cn_noloc.indexed.hdc,encoded=wonder_data/encoded_noloc \
  --family name=loc-indexed,concepts=cn_loc.hdc,indexed=cn_loc.indexed.hdc
```

**Relation roles (format v2).** Each edge now records its ConceptNet relation in the upper 7
bits of `SynapseEdge::plasticity_flags` (bit 0 stays "plastic"); `.hdc` format version 2, and v1
files still open with every edge read as `Untyped`. The compiler keeps 13 relations (now
including `AtLocation`; `--exclude-relation AtLocation` rebuilds the old graph) and writes
`<out>.source` with the dataset credit (ConceptNet 5.7, CC BY-SA 4.0). Similarity and relations
stay separate: random indexing bundles neighbours unbound, scaled by a per-relation weight
table (`--index-relation-weight Causes=0.5`; defaults IsA, RelatedTo, AtLocation, PartOf,
Synonym 1.0, Antonym and DistinctFrom 0, everything else 0.5). Seeded role vectors
(`codec_lang::semantic::role_vector`) are used only by relational queries:

```bash
wonder what fire Causes --concepts conceptnet.hdc   # X's targets for one relation
wonder why fire --concepts conceptnet.hdc           # Causes / HasPrerequisite back up to 2 hops
```

Answers name only stored edges, each credited to its image's dataset and marked `read` (from the
base graph; later sources can be marked `observed` or `tested`). `what` ranks a concept's edges
by unbinding a `role ⊗ target` record; on ConceptNet that probe alone mislabels about 9% of hits
and saturates above ~64 edges, so the stored relation id decides membership.

`wonder eval` splits books by id hash into a tune half and a held-out half, fits IDF on the tune
books, scores atomic and each indexed image with and without encode-time neighbours and IDF,
picks the best per family on the tune set, and reports held-out mean similarity for
same-chapter, same-book-other-chapter and different-book pairs, their gap, and nearest-neighbour
accuracy (with its chance level). The table is also saved to `wonder_data/eval_report.md`.
A second table checks topic by catalog subject: among held-out paragraphs from *different*
books, it compares pairs whose books share a Gutenberg subject heading (main heading only, the
part before ` -- `) with pairs that share none, plus a nearest-other-book accuracy.

`wonder inspect-matching --concepts conceptnet.hdc` re-reads 20 random held-out paragraphs from
the mirror into memory only (nothing is written), and prints each with the concepts it matched,
its match rate (share of content words matched) and its fuzzy matches below 0.8 similarity.

**Phase 3, sequence prediction (neuron transition memory).** `wonder learn` reads the encoded
books in a fixed shuffled order: 5% are held out by id hash and never learned from, and 10% of
the rest form a dev split that is only used to choose the carryover weight. For each pair of
consecutive paragraphs, the current paragraph's 8 highest-IDF concepts are keys. Each key is
routed to its 3 nearest "neurons" by similarity: the concept's random-indexing vector against
each neuron's centroid. Each of those neurons stores `bind(key, next)`, where `next` is the
IDF-weighted vector of the next paragraph's 16 strongest concepts. A neuron keeps its last 256
writes as vote totals. Every 32 writes it measures crosstalk (how close the readouts for its own
newest keys are to noise). Above 0.94 it splits: its members are sorted into two groups by
similarity and each half is rebuilt from its own writes. A neuron not written for 20,000 pairs
merges into its nearest neighbour. It starts with 24 neurons and may never exceed 5% of the
concepts seen in training. No minimum, no gradients, nothing compared all against all.

A prediction is the current paragraph's concepts plus the neurons' predicted transitions:
`w · current + (1 − w) · transitions`. The weight `w` is chosen from 0, 0.1, ..., 1 on the dev
split by mean similarity and logged to `carry.tsv` before any held-out scoring. The comparison
arm uses per-concept transition counts (top 32 per concept, decay 0.999) with the same
carryover, trained on the same books. Training fails if its peak memory goes over 1 GB
(`--memory-budget-mb`).

```bash
wonder learn --data-dir wonder_data --concepts conceptnet.hdc     # writes learn_report.md
```

The held-out report gives similarity, recall@10 and recall@10 on new concepts only (concepts of
the next paragraph that are not in the current one) for the neurons, the counts arm and the
baselines (random, most frequent, repeat previous), each with standard errors. Files:
`wonder.hdc` (one node per neuron: its memory vector), `wonder.hdc.neurons` (centroids, routes,
settings), `transitions.bin` (counts arm), `carry.tsv`, `learn_log.tsv` (neurons, splits, merges
and peak memory per checkpoint), `concept_errors.tsv` (per-concept prediction error) and the
bounded replay reservoir `replay.bin` for later dreaming. All of them live in `wonder_data/` and
can be deleted.

**Anti-cheat test.** `anti_cheat/pool.txt` lists 48 Gutenberg books that peesoML never trains
on: `wonder fetch` skips them and `wonder learn` refuses a data directory that holds one (the
list is compiled into the binary). Each run of `anti_cheat/run.py` draws a fresh seed, fetches a
random handful of pool books into a scratch directory, also invents a small "language" from
random rules, and scores the model against random, most-frequent and repeat-previous on the
same items (recall@10, similarity, standard errors, CPU time, peak memory). It ends with SHA-256
hashes of `anti_cheat/` and one PASS/FAIL line. See `anti_cheat/README.md`.

```bash
python3 anti_cheat/run.py --concepts conceptnet.hdc --train-data wonder_data
```

---

### 8. Answering questions (`peeso-cli chat`)

`peeso-cli chat` answers a small set of question types recognised by fixed rules: greetings,
"what is X", "what is X used for", "where is/do X", "what does X cause", "what could cause X",
"why X", "opposite of X", "is X Y", "where did you learn that", "remember that ..." and questions
about what was remembered. Answers come from every knowledge source given: ConceptNet images
(typed relations), Linked Open Data images (`rdf:type`/`rdfs:subClassOf` as IsA, `owl:sameAs`,
`owl:disjointWith`) and the seed pack (`data/common_sense_seed.toml`, matched on its tokens).

Each question type has a relation priority ("what is": IsA, then HasProperty, then UsedFor, then
the rest); within it facts rank by how many sources agree (ConceptNet contributors, plus one per
other source saying the same thing), then by weight. Facts below `--plain` are never shown ("I
don't know" when nothing is left). Of the rest it shows the best answer, plus up to two more of the
same relation whose support (weight × agreeing sources) is at least `--ratio` of the best's.
Where ConceptNet tags a concept's facts with WordNet senses (cat: animal, person, ...) it answers
only from the sense with the most facts, or the one the question names; untagged facts are kept and
a tie keeps every sense (`--no-senses` turns this off). The cut-offs, the seed-pack match share and
the recall threshold are set on `data/answer_dev.tsv` (128 questions, none from
EVAL_QUESTIONS.md) with `peeso-cli answer-dev`. "Where did you learn that?" names each fact's own
dataset and licence (ConceptNet's per-edge provenance in `<image>.edgeinfo`), the LOD dumps, or
the seed pack.

Three reasoning questions follow stored edges only. "What do X and Y have in common?" lists
facts both share (same relation, same target). "If X stops / is removed, what happens?" lists what
depends on X directly (`HasPrerequisite` X, X `UsedFor`) and, through those, what depends on it
indirectly (two hops). "Why ...?" runs the same cause search as `wonder why` (`Causes` backwards and
`HasPrerequisite`, two hops) plus matching seed-pack explanations, labels every step "read" with
its source, and with several candidates says it can't be sure which one applies. Sense ties go to
the sense WordNet lists first: `peeso-cli sense-ranks --wordnet <WordNet 3.0 dict> --out
conceptnet.hdc.senseranks` reads WordNet's sense order (WordNet 3.0 licence, Princeton University).

"Remember that ..." stores a record in `personal.hdc.records`: subject, relation, slot (when,
where, who, what), value, the sentence, the date and the source ("told by user"). Recall matches
the question's words against the subject and relation and the slot asked for. "Forget that ..."
deletes the best-matching record. `peeso-cli memory list | search <text> | show <id> | edit <id>
field=value | delete <id>` shows and changes everything it knows about you, with where each record
came from. Deleting removes the record and its bridge in `personal.hdc`; every change is logged
in `personal.hdc.audit.log` (date, action, record id, never the content). Sentences remembered in
the old format (`personal.hdc.lang`) are moved into records on first open.

```bash
peeso-cli compile-conceptnet --input conceptnet-assertions-5.7.0.csv.gz --out conceptnet.hdc --min-weight 1.0 --max-nodes 2000000
peeso-cli compile-lod --catalog lod_bootstrap/lod-data.json --rdf-dir lod_bootstrap/rdf --out lod_base.hdc
peeso-cli chat --concepts conceptnet.hdc --lod lod_base.hdc --seed data/common_sense_seed.toml --personal personal.hdc
peeso-cli memory list --personal personal.hdc
```

### 9. Wikidata IT subset (`peeso-cli wikidata-fetch`, `compile-wikidata`)

An IT and computing subset of Wikidata (hardware, networking, software, protocols, file systems,
operating systems, storage; roots in `data/wikidata/roots.tsv`, each checked against its
English label before use) is fetched through the Wikidata Query Service with bounded queries:
the subclasses of each root and its instances with enough sitelinks (at most 20,000 per root),
then statements and English labels and aliases for batches of 200 items. One query every 5
seconds, a clear User-Agent with no personal details (add your own contact with `--contact`),
90 s timeouts, retries that honour `Retry-After`, 64 MB per answer. Every answer is cached in
`wikidata_cache/` as returned and never asked for again, so `compile-wikidata` runs offline.
No full dump is downloaded.

`instance of` (P31) and `subclass of` (P279) become IsA, `part of` (P361) PartOf, `has use`
(P366) UsedFor, `has effect` (P1542) Causes, and `has cause` (P828) Causes the other way round;
English aliases become Synonym. Each item's English Wikipedia title (its sitelink) is kept in
`wikidata.hdc.sitelinks` for search. The image is its own removable `wikidata.hdc` and answers
search it with `--wikidata`. Every fact credits its item and statement ID ("Wikidata (CC0 1.0)
[Q… P31 statement Q…$…]"). Wikidata is CC0 1.0.

```bash
peeso-cli wikidata-fetch --cache wikidata_cache           # the only step that needs the network
peeso-cli compile-wikidata --cache wikidata_cache --out wikidata.hdc
peeso-cli chat --concepts conceptnet.hdc --wikidata wikidata.hdc --lod lod_base.hdc --seed data/common_sense_seed.toml
```

### 10. Facts read online (`peeso-cli online`)

Online is a bonus: with the network off, or without `online.hdc`, peesoML answers exactly as
before. `peeso-cli online read <url>` fetches one page politely (robots.txt obeyed, one request
per site every 5 s, clear User-Agent, timeouts, 2 MB limit, HTML only), extracts its main text
with trafilatura-rust, finds facts with fixed pattern rules ("X causes Y", "X can cause Y",
"X is caused by Y", "X requires/needs Y", "X is a/an Y", "X is used for/to Y"), keeps only
noun phrases with a noun head on both sides (WordNet word classes, built once with
`peeso-cli online word-classes --wordnet <dict dir> --out conceptnet.hdc.wordclasses`), maps them to concepts with the existing matcher and throws the text away. Facts go into
the quarantine overlay `online.hdc`, each with URL, page title, site, date and licence, labelled
"read online". An answer uses one only with its credit; it becomes trusted when two independent
sites agree or you approve it (`peeso-cli memory approve o<id>`). `peeso-cli memory list`
shows online facts as `o<id>` next to the others; `edit` and `delete` work on them too.

Facts come only from the first two sentences of Wikipedia and ArchWiki pages, with the page
title as subject ("Btrfs is a … file system"); other sites are skipped and the six general
patterns are off (`--general-patterns` turns them on for comparison only).

**Search** (`chat --search`, off by default): when an answer would be "I don't know", peesoML
looks the question's concept, and nothing else, up on Wikipedia (by title) and ArchWiki (its
search), reads one page each, keeps the lead facts in `online.hdc` and answers "According to
the ArchWiki page on X: …". Every query is shown and logged; `peeso-cli online log` lists them.
When the concept's dominant sense is a Wikidata item, its own Wikipedia title (sitelink) is
used. A disambiguation page is followed only to the listed meaning whose wording matches the
sense or the question; otherwise the answer stays "I don't know". Main text comes from
trafilatura-rust, with legible (a Readability.js port) as the fallback for pages where it
finds under 500 characters (`--extractor fallback|trafilatura|legible`).

```bash
peeso-cli online read https://wiki.archlinux.org/title/Btrfs --concepts conceptnet.hdc --wikidata wikidata.hdc
peeso-cli chat --concepts conceptnet.hdc --wikidata wikidata.hdc --online online.hdc --search
peeso-cli online log --online online.hdc
peeso-cli online test-pages --dir saved_pages --online /tmp/test.hdc --facts facts.tsv --concepts conceptnet.hdc
```

## Architecture & Module Boundaries

Every crate enforces strict separation of concerns documented in its `CONTRACT.md` and keeps every Rust source file under **300 lines**:

| Crate | Contract | Responsibilities | Strictly Forbidden |
| :--- | :--- | :--- | :--- |
| [`hdc-math`](crates/hdc-math/CONTRACT.md) | Pure math | `HyperVector10k([u64; 160])`, seeding, XOR bind, stack-only bundle, XNOR+popcnt similarity | File I/O, syscalls, heap allocations in math paths |
| [`storage-mmap`](crates/storage-mmap/CONTRACT.md) | Zero-copy I/O | `HdcSuperblock`, `NodeMeta`, `SynapseEdge`, `.hdc` writer, `mmap` + `madvise` reader | Deserializing Cold `.hdc` files into `Vec` or `HashMap` |
| [`snn-kernel`](crates/snn-kernel/CONTRACT.md) | 3-tier SNN | `HotRingBuffer` (`mlock`), `WarmOverlay`, LIF ticks, STDP, `personal.hdc` bridges, `--trace` | UI frameworks, HTTP/networking, language parsers |
| [`codec-lang`](crates/codec-lang/CONTRACT.md) | Translation | `.lang` rule packs, `common_sense_seed.toml` parser, URI/token encoding, Hot realization | Mutating Cold storage directly, hardcoded translations |
| [`wonder`](crates/wonder/CONTRACT.md) | Book reader | Gutenberg offline-catalog fetcher, boilerplate stripping, resumable manifest (later: concept encoding, sequence prediction, training daemon) | Crawling gutenberg.org, storing book text, writing `base.hdc`/`personal.hdc`, neural-net weights |
| [`peeso-cli`](crates/peeso-cli/CONTRACT.md) | Thin CLI | `compile-base`, `compile-lod`, `compile-conceptnet`, multi-file `run` REPL (repeatable `--lod`), interactive `1`/`0` feedback | Raw pointer logic, direct `mmap`/`mlock`, HDC bitwise math |

---

## Getting Started

### Prerequisites
- Linux (uses `libc::mmap`, `libc::madvise`, and `libc::mlock`)
- Rust toolchain (Edition 2024). Builds target a portable baseline CPU (x86-64-v2 or generic aarch64, set in [`.cargo/config.toml`](.cargo/config.toml)); never `target-cpu=native`, whose binaries crash on other CPUs. `scripts/check-baseline-cpu.sh` runs the release binaries on an emulated baseline CPU (QEMU), and CI does the same for x86_64 and aarch64.

### 1. Build & Run the Test Suite

```bash
RUSTFLAGS="-D warnings -C target-cpu=x86-64-v2" cargo test --workspace
```

The workspace suite verifies:
- `hdc-math`: 100% self-similarity, ~50.0% orthogonality across random 10k-bit vectors, XOR invertibility, and majority-vote bundling.
- `storage-mmap`: `#[repr(C)]` struct sizes/alignments and zero-copy write + `mmap` round-trips.
- `snn-kernel`: 64-slot ring eviction, LIF decay, Cold→Warm→Hot promotion, and STDP LTP/LTD.
- [`tests/golden_phase1.rs`](tests/golden_phase1.rs): Spanish `.lang` query matching an English concept in Cold `.hdc` disk, promoting to Hot, triggering STDP, and outputting Python code.
- [`tests/golden_phase2.rs`](tests/golden_phase2.rs): Compiling `data/common_sense_seed.toml` (44 triples / 88 nodes), testing Day-1 diagnostics, and verifying `1` (positive) boosts and `0` (negative) suppresses/evicts resonance across `personal.hdc` reloads.
- [`tests/golden_lod.rs`](tests/golden_lod.rs): Streaming multi-domain N-Triples compilation, `"domain": "user-generated"` filtering, and cross-domain `owl:sameAs` retrieval across composed `common_sense.hdc` + `lod_base.hdc`.
- [`tests/golden_wonder_fetch.rs`](tests/golden_wonder_fetch.rs): Boilerplate stripping and chapter detection on three sample books (modern UTF-8, 2000s CRLF, 1990s Latin-1 small print) and a manifest that resumes after a torn write and a failed download without refetching.
- [`tests/golden_wonder_encode.rs`](tests/golden_wonder_encode.rs): Phrase, plural and misspelling matching; same-topic paragraphs score clearly more similar than unrelated ones; encoding deletes the spooled text, leaves the concept image untouched, and stored files contain no run of book words.
- [`tests/golden_wonder_eval.rs`](tests/golden_wonder_eval.rs): Synthetic graph where same-chapter paragraphs share topics but rarely words: indexed vectors separate chapters (held-out NN accuracy 1.0) where atomic ones barely do (0.27), and a mismatched indexed image is refused.
- [`tests/golden_conceptnet.rs`](tests/golden_conceptnet.rs): Streaming a gzipped ConceptNet TSV fixture, weight / language / relation filtering, `--max-nodes` capping, antonym inhibition, and REPL recall across `common_sense.hdc` + `lod_base.hdc` + `conceptnet.hdc` + `personal.hdc`.

### 2. Compile Base & LOD Knowledge Graphs

```bash
# Compile the 44-triple Common-Sense graph into immutable base.hdc
cargo run --release -p peeso-cli -- compile-base \
  --seed data/common_sense_seed.toml \
  --out common_sense.hdc

# Compile the bootstrap W3C schemas (or any LOD .nt/.ttl dump directory) into lod_base.hdc
cargo run --release -p peeso-cli -- compile-lod \
  --catalog lod_bootstrap/lod-data.json \
  --rdf-dir lod_bootstrap/rdf \
  --out lod_base.hdc \
  --max-nodes 1000000

# Stream the ConceptNet 5.7 dump (kept under the gitignored data/conceptnet/) into conceptnet.hdc
cargo run --release -p peeso-cli -- compile-conceptnet \
  --input data/conceptnet/conceptnet-assertions-5.7.0.csv.gz \
  --out conceptnet.hdc \
  --lang en --min-weight 1.5 --max-nodes 250000
```

### 3. Run the Interactive REPL (`--trace`)

```bash
cargo run --release -p peeso-cli -- run \
  --base common_sense.hdc \
  --lod lod_base.hdc \
  --lod conceptnet.hdc \
  --personal personal.hdc \
  --seed data/common_sense_seed.toml \
  --trace
```

Example session:

```text
peesoML REPL ready (base_nodes=88, lod_nodes=231, bridges=0, trace=true). Type `exit` to quit.
peeso> why is my wifi dropping when the 24ghz microwave runs
[TRACE tick=0] COLD_MATCH concept=30 idx=4 sim=0.8161
[TRACE tick=0] PROMOTE_WARM concept=30 cold_idx=4
[TRACE tick=1] SPIKE concept=30 potential=1.126
[TRACE tick=1] PROMOTE_HOT concept=30 evicted=None
[concept=30 resonance=1.126] [L1] microwave_24ghz -> wifi_drop: 2.4 GHz microwave leakage saturates 802.11 ISM channels, causing packet loss and Wi-Fi drops. Switch clients to 5 GHz or 6 GHz.
Feedback [1 = up, 0 = down, Enter = skip]: 1
[TRACE tick=1] DOPAMINE_LTP target=30 new_weight=0.500
Updated personal.hdc synapse weight -> 0.500
peeso>
```

---

## Docker & Container Usage

Container definitions live in [`docker/`](docker/README.md):

```bash
# Build image (pre-compiles common_sense.hdc and lod_base.hdc inside the image)
docker build -f docker/Dockerfile -t peesoml:latest .

# Run interactive REPL with IPC_LOCK (for 80 KiB mlock Hot ring) and persistent /data volume
docker compose -f docker/docker-compose.yml run --rm peesoml
```

To export the image as a portable archive for another Docker host, run `docker save peesoml:latest | gzip -9 > peesoml-image.tar.gz`, run with interactive TTY (`-it`), mount a persistent volume at `/data` for `personal.hdc`, and optionally grant `IPC_LOCK` (`memlock` unlimited) for `HotRingBuffer` memory locking.
