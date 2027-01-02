# peesoML

> **Private, brain-inspired local AI that learns your habits—zero subscriptions or harvesting.**

**peesoML** is a deterministic, CPU-first personal AI written in Rust. There are no LLMs in it, and no transformers in its thinking: facts, reasoning, routing and wording. (Optional plugins for hearing, speech and sight may use one; none ships yet.) Knowledge lives in 10,240-bit binary hypervectors and typed edges inside 4 KB-aligned, memory-mapped `.hdc` images, and questions are answered by fixed rules over those edges. Every fact keeps its source, and when nothing is strong enough it says "I don't know" instead of guessing. The project's rules are in [PRINCIPLES.md](PRINCIPLES.md), every decision and its reason is in [DECISIONS.md](DECISIONS.md), and crate boundaries are in [ARCHITECTURE.md](ARCHITECTURE.md).

---

## peeso in two minutes

peeso is an assistant you run on your own computer. You ask it something in plain English, and it looks the
answer up in knowledge files on your disk. Every fact it says comes from a source it can name. When it has none,
it says that it doesn't know. It also remembers what you tell it, in files that only you hold and can read, edit or delete.

It isn't a language model like ChatGPT: it doesn't make up text, so it can't write an essay for you, and it
understands fewer ways of asking. In return it runs on an ordinary processor and can show where each fact came from.

```mermaid
flowchart TD
    Q["You ask a question"] --> S["Is someone in danger? Then a helpline first"]
    S --> U["Work out what is meant: small talk, a sum, a follow-up, a question"]
    U --> K["Look it up: what you told it, the almanac, the dictionary, the facts"]
    K --> F{"Good enough?"}
    F -->|"yes"| A["Put it in a sentence and keep its source"]
    F -->|"no"| N["'I don't know', or an offer to look it up online if you allowed that"]
    A --> C["Last checks: your content settings, no slurs"]
    N --> C
    C --> R["The reply"]
```

**What works today**

- Questions about everyday things, computers, words, places and capitals; sums, dates and holidays; follow-ups such as "and where?".
- A helpline for your country when someone writes of suicide, or of abuse, sexual violence or trafficking.
  [It misses some, and it is no replacement for a person.](#abuse-and-trafficking)
- "Remember that …" and "forget that …", with a list you can search and change.
- "Where did you learn that?" or just "source?" names the source of the last answer, and "what sources do you use?"
  lists them all with their [licences](#sources).
- A chat page for everyone at home, on phones too ([deploy/librechat](deploy/librechat/README.md)), or the terminal.
- Looking things up on Wikipedia and ArchWiki, if you turn it on.
- Warning signs on your hard drives (`peeso-cli watch drives`).

**What doesn't, yet**

- It can't do things for you (book, play, send, set a reminder), hear, speak or see pictures.
- It can't write longer text, and it misses many wordings.
- It knows only what is in its files. Knowing when a fact was true, a settings page and voice are [planned](#plans), not built.

To try it, go to [Getting Started](#getting-started) or run the [container](docker/README.md).

---

## Adults only

Adults only. peesoML is for people aged 18 and over. By setting it up or creating an account, you confirm you are 18 or older. Adults who install or use peesoML are responsible for making sure children can't use it, hear its responses or see its output. That includes placing speakers and screens where children won't hear or see them, and keeping accounts and devices protected with passwords or passkeys. peesoML does not verify ages and is not designed or tested for children.

The full terms, and where this clause is shown (first-time setup, account creation, voice-device setup), are in [TERMS.md](TERMS.md).

---

## Intended Goal

Modern AI assistants typically force a trade-off between capability and privacy: either send your queries and habits to subscription cloud APIs, or dedicate gigabytes of VRAM to static local weights that never adapt to how *you* actually work.

peesoML is built around three core goals:

1. **Local, private and subscription-free:** compiling knowledge, answering and remembering all run on your own CPU. Going online is an opt-in bonus (a Wikidata import, reading a page you ask for, `chat --search`); with the network off peesoML answers exactly as before, and nothing about you is sent anywhere. A look-up sends only the name of the thing asked about, never your question. There is one exception: in a crisis, with no country set, your IP address is looked up to find the right helpline (see [Someone in crisis](#someone-in-crisis); it can be switched off).
2. **Hardware-friendly, zero-copy execution:** knowledge graphs are memory-mapped straight from disk and never deserialized into heap collections. Most questions take a few milliseconds and stay inside a 256 MB memory limit; "what if" questions take about 60 ms (200 questions on 2026-12-28 with ConceptNet, LOD, the IT pack, the almanac and the dictionary on a 4-core cloud machine: median 2.5 to 5 ms, 95th percentile 64 ms, peak 198 MB). Builds target a portable baseline CPU, with faster paths picked at runtime.
3. **Honest, auditable, removable layers:** base images are read-only. What you tell it lives in separate, deletable files that you can list, search, edit and delete (`peeso-cli memory`). Facts read online stay in a quarantine overlay until two sites agree or you approve them. Every answer can say where it learned that.

---

## What is in `main` today

**On** works without asking for it. **Off** is built, but you turn it on. **Experimental** and **planned** are not something to rely on.

| Part | Command or switch | Status |
| :--- | :--- | :--- |
| Answering questions | `peeso-cli chat` | **On.** Fixed rules over stored facts, each with its source. The last scored run of [EVAL_QUESTIONS.md](EVAL_QUESTIONS.md), on 2026-12-19, gave 23 of 40. |
| Understanding | part of `chat` | **On.** Other wordings, follow-ups, small talk, sums, dates, holidays. One small linear classifier asks "Did you mean …?" when the rules fail. |
| Personal memory | "remember that …", `peeso-cli memory` | **On.** List, search, show, edit, delete, and a log that never holds the content. |
| Fairness check and slur safety net | `peeso-cli fairness` | **On.** `--no-fairness` turns off the check on facts; the safety net on replies can't be turned off. |
| Helpline in a crisis | `peeso-cli setup --country` | **On.** See [Someone in crisis](#someone-in-crisis). |
| Help after abuse or trafficking | `peeso-cli setup --country` | **On.** About 1 in 6 test messages were missed, most of them hints. See [Abuse and trafficking](#abuse-and-trafficking). |
| Adult definitions held back | `account set <name> adult-factual on` to show them | **On** (content off by default). |
| Knowledge | `compile-*`, `build-base` | Each source is its own removable file, used when you pass it (in the container: when it is built): ConceptNet 5.7 (756k concepts, 3.6M edges), Linked Open Data, the Wikidata IT subset (58,810 edges), the Wikidata almanac, Open English WordNet, English Wiktionary, Wikipedia's list of computing abbreviations, the IT pack (268 facts) and the seed pack (44). |
| Contradicting facts, close words | `conflicts`, `compile-near` | Used once you have built their files. The container doesn't build them. |
| API for chat apps | `serve --api`, `PEESO_API` | **Off.** On in the [LibreChat setup](deploy/librechat/README.md). |
| Looking things up | `chat --search`, `PEESO_SEARCH` | **Off.** Wikipedia and ArchWiki only: the opening sentences and, on Wikipedia, the box of key facts. |
| Thinking about open questions | `--think`, `PEESO_THINK` | **Off.** |
| Reports of bad replies | "report this" | **On**, but nothing is saved until you type it. |
| Pause for backups | `peeso-cli maintenance` | Works; you run it from your backup script. See [Backups](#backups). |
| Watching drives | `peeso-cli watch` | Works; you run it yourself. It says "check this drive", never "will fail". |
| Inheritance ("As a Y, X is probably …") | `--inherit` | **Off:** it was wrong more often than right. |
| Conversational engine (phrasing network) | `--converse on` | **Experimental, off.** Built up to Phase 4. The trained model isn't in the repository or the container image, so you have to train it first. |
| Reading books | `wonder` | **Parked.** It failed the anti-cheat test. `wonder why` is still used for "why" questions. |
| SNN tiers (hot, warm, cold) | `peeso-cli run` | **Legacy.** Retired from answering on 2026-12-19 ([benchmark](bench/2026-12-19-tiers/tiers-benchmark.md)). |
| Membrane (linking peeso's own sources) | none | **Experimental**, on the branch `experimental` only, not in `main`. |
| Historian, control panel, voice, computer use and more | none | **Planned, not built.** See [Plans](#plans). |

### Every switch and its default

In the container these are environment variables in the compose file. `chat` and `serve` take the flags.

| Variable | Flag | Default | What it does |
| :--- | :--- | :--- | :--- |
| `PEESO_API` | `serve --api` | off (LibreChat setup: on) | The API for chat apps |
| `PEESO_API_SOURCE_LINE` | `serve --source-line <mode>` | `never` (LibreChat setup: `when-needed`) | When a reply ends with "Source: …": `when-needed`, `always` or `never`. See [the API](#15-an-api-for-chat-apps-peeso-cli-serve---api) |
| `PEESO_WORLD` | `--almanac <file>` | not set: used once built. The compose files say off | People, places and counts from Wikidata; `on` also fetches them |
| `PEESO_SEARCH` | `--search`, `--search-always` | off | `ask` offers to look things up, `always` doesn't ask |
| `PEESO_THINK` | `--think` | off | Keeps open questions for `peeso-cli think` |
| `PEESO_MISSED` | `serve --missed`, `chat --no-missed` | off for the API, on for `chat` | Keeps a list of questions it couldn't answer |
| `PEESO_REPORT_DAYS` | `--report-days` | 30 | Days a "report this" file is kept; 0 keeps it |
| `PEESO_KEEP_WIKTIONARY` | none | on | Keeps the Wiktionary download (about 1.7 GB) so that the dictionary can be built again without one |
| `PEESO_BACKUP_PAUSE` | `maintenance flush --for` | 15 minutes | Longest pause for a backup |
| `PEESO_COUNTRY` | `--country`, `setup --country` | not set | Your country, for the helpline and holidays |
| none | `--no-crisis-lookup`, `setup --crisis-lookup off` | lookup on | Finds the country from the IP address in a crisis when none is set |
| none | `--locate` | off | Looks the country up once a day instead |
| `PEESO_CONVERSE` | `--converse on\|off`, `--converse-model` | off | The conversational engine |
| none | `--inherit` | off | One-hop inheritance |
| none | `--no-senses` | senses on | Mixes all meanings of a word |
| none | `--no-fairness` | check on | Answers without the fairness check on facts |
| none | `account set <name> profanity\|adult-factual on` | both off | Content levels, for each account |

Paths, download addresses and the account a container command works for have variables too
(`PEESO_USER`, `PEESO_MAINTENANCE`, `PEESO_COUNTRY_SERVICE`, `PEESO_BASE_FORMAT`, …); they are explained in
[docker/peeso-entrypoint.sh](docker/peeso-entrypoint.sh) and [docker/peeso-base.sh](docker/peeso-base.sh).

---

## How peesoML Works

`peeso-cli chat` and `serve --api` answer through the same steps. Each step runs only when the one before had no
answer, cheapest first (`crates/answer/src/turn.rs`), and every fact comes from a stored record or edge:

```mermaid
flowchart TD
    Q["Question"] --> Crisis["Crisis and abuse check, before any command or answer (answer, understand)"]
    Crisis --> Rep["'Report this' (reports)"]
    Rep --> Pend["An answer to what peeso just asked or offered"]
    Pend --> Talk["Small talk, sums, clock, holidays, follow-ups (understand)"]
    Talk --> Rec["Who, when, where, how many, capitals (almanac)"]
    Rec --> Mean["'What does X mean?' (dictionary)"]
    Mean --> Exact["The exact rules: what is, used for, where, causes, why, what if, opposite, in common, remember"]
    Exact --> Word["The same question in other wordings, then 'what is X?' from the dictionary"]
    Word --> Close["A close word, a request it can't carry out, the classifier: 'Did you mean …?'"]
    Close --> IDK["I don't know (with --search: an offer to look it up)"]

    Exact --> Names["Exact name lookup in every image"]
    Names --> Src["ConceptNet, Wikidata, LOD, IT pack, seed pack, online.hdc"]
    Src --> Sense["Pick the sense, hold back unfair and contradicted facts, rank"]
    Sense --> Cut{"Above the cut-offs?"}
    Cut -->|"no: what you told it, else the next step"| Word
    Cut -->|"yes"| Say["Sentence from data/answer.lang, with its sources"]
    Say --> Conv["Conversational engine, only with --converse on"]
    Conv --> Gate["Content levels (content), then the slur safety net (fairness)"]
    IDK --> Gate
    Gate --> Reply["Reply; over the API with the field sources"]
```

What you told it ("remember that …") is searched first for a question about yourself or one the rules can't place, and
otherwise after the facts. The arrows from the other steps to the reply are left out; they all pass the same last checks.

The sections below describe each part, starting with the HDC core that every image is built from.

### 1. Hyperdimensional Computing Core (`hdc-math`)

All concepts, entities, and queries are represented as **`HyperVector10k`**: a 64-byte-aligned `[u64; 160]` bit array (`10,240` bits = `1,280` bytes). Because random 10,240-bit vectors sit near 50% Hamming similarity (~5,120 matching bits), millions of distinct concepts are nearly orthogonal in high-dimensional space.

`hdc-math` provides pure, stateless, zero-allocation primitives:
- **Deterministic Generation (`from_seed`, `from_label`):** Expands a 64-bit seed (or FNV-1a hashed UTF-8 label) into 160 `u64` words via SplitMix64.
- **Bind (`bind` / `^`):** Word-wise XOR (`a ^ b`), creating an invertible associative binding (`a.bind(b).bind(b) == a`) orthogonal to both operands.
- **Permute (`permute`):** Circular word and bit rotation used to distinguish structural roles (for example, separating a triple's `cause` node from its `effect` node).
- **Bundle (`bundle`):** Stack-only (`[0u32; 64]` counters, zero heap allocations) majority-vote superposition across slices of hypervectors with a deterministic tie-breaker.
- **Hardware-Accelerated Similarity (`matching_bits`, `similarity`):** Computes `(!(a[i] ^ b[i])).count_ones()` across all 160 words—compiled for a portable baseline (x86-64-v2 with `POPCNT`, or generic aarch64), with an AVX2 path picked at runtime when the CPU has it (`hdc_math::simd`).

### 2. Three-Tier Memory Architecture (`storage-mmap` & `snn-kernel`, legacy)

> **Retired from answering (2026-12-19).** Plain mmap is the official storage and lookup path; the Hot and Warm tiers below are used only by the legacy `peeso-cli run` REPL. See [bench/2026-12-19-tiers](bench/2026-12-19-tiers/tiers-benchmark.md). The `.hdc` file layout is unchanged and used by every image.

peesoML organizes memory like a tiered cache hierarchy so large Cold graphs can reside on disk without deserializing into heap `Vec` or `HashMap` tables:

| Tier | Backing Store | Capacity / Layout | Purpose |
| :--- | :--- | :--- | :--- |
| **HOT** | CPU L2/L3 Cache (`HotRingBuffer`) | 64 slots × 1,280 B = **80 KiB**, `libc::mlock`-pinned | Holds the most recently spiked active concepts for instant recall and realization. |
| **WARM** | System RAM (`WarmOverlay`) | Dynamic active `WarmNode`s, `PlasticSynapse`s, and `PlasticBridge`s | Integrates incoming current, applies LIF decay, runs STDP updates, and saves personal feedback. |
| **COLD** | NVMe/SSD Disk (`HdcMmap`) | 4 KB page-aligned `.hdc` binary image via `mmap` + `madvise` | Zero-copy read-only storage for `common_sense.hdc` and `lod_base.hdc`. |

#### Binary `.hdc` File Layout (`storage-mmap`)
Every `.hdc` file uses `#[repr(C)]` POD records validated at compile time with `const` size/alignment assertions:
- **`HdcSuperblock` (`#[repr(C, align(4096))]`, 4,096 B):** Magic bytes `"PEESOHDC"`, format version `2` (version 1 files still open), superblock flags (`ReadOnlyBase = 1`, `PersonalOverlay = 2`), node/edge counts, 64-byte-aligned section offsets, page-aligned total size, and FNV-1a checksum.
- **`HyperVector10k` (`#[repr(C, align(64))]`, 1,280 B/node):** Contiguous array of 10,240-bit concept vectors.
- **`NodeMeta` (`#[repr(C, align(32))]`, 32 B/node):** `concept_id`, outgoing edge slice `(edge_start, edge_len)`, `flags` (`ReadOnlyBase` / `PlasticPersonal`), `base_potential`, `base_salience_q16` (`RESTING_SALIENCE_Q16 = 6_554`, ~0.10 resting floor), `plasticity_flags`, `tag`, and `last_spike_tick`.
- **`SynapseEdge` (`#[repr(C, align(8))]`, 8 B/edge):** `target_idx`, signed Q15 weight (`weight_q15: i16`, enabling both excitatory `+` and inhibitory `-` edges), `delay_ticks`, and `plasticity_flags`.

### 3. LIF Spiking Dynamics & Interactive STDP (`snn-kernel`, legacy `run` REPL only)

Each query advances the Leaky Integrate-and-Fire (LIF) kernel (`SnnKernel`) through a deterministic sequence:

1. **Cold Resonance Scan (`stimulate`):** Computes `query.similarity(vec)` directly against the `mmap`-backed Cold hypervectors. Any node meeting `cold_match_threshold` (`0.58`) is promoted to Warm with `potential = base_potential + sim * 1.18`, and its Cold `SynapseEdge` links are staged into Warm.
2. **Personal Bridge Injection (`apply_personal_bridges_multi`):** Compares `query` against learned `PlasticBridge` entries loaded from `personal.hdc`. Matching bridges add `sim * weight` (positive for rewarded habits, negative for penalized misfires) to the target node's Warm/Hot potential.
3. **Membrane Decay & Spike Firing (`tick_multi`):**
   - Applies exponential decay (`decay_factor = 0.85`) to Hot and Warm potentials.
   - Any Warm node with `potential >= firing_threshold` (`0.80`) fires a spike: its Warm potential resets to `reset_potential` (`0.1`), it is promoted into the 80 KiB `HotRingBuffer` (evicting the oldest ring slot once all 64 slots fill), and it propagates weighted current (`weight.max(0.0) * synaptic_gain`) to connected neighbors.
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
- **Filters:** keeps assertions whose start and end nodes are both `/c/{--lang}/...`, whose `meta_json` weight is `>= --min-weight`, and whose relation is one of `Causes`, `UsedFor`, `IsA`, `PartOf`, `AtLocation`, `HasProperty`, `CapableOf`, `HasPrerequisite`, `MotivatedByGoal`, `RelatedTo`, `Synonym`, `Antonym`, `DistinctFrom`.
- **Signed synapses:** excitatory relations get `weight_q15 = +0.1 × assertion weight` (saturating at weight 10), so typical assertions prime neighbours below threshold rather than flooding Hot; `Antonym` and `DistinctFrom` get the negated (inhibitory) weight. Symmetric relations (`RelatedTo`, `Synonym`, `Antonym`, `DistinctFrom`) are wired both ways; one edge is kept per (target, relation), so a strong `RelatedTo` no longer hides a typed fact such as `hot Antonym cold`.
- **Phrase vectors:** URIs are normalized (`/c/en/bank_card/n` → `bank card`, senses merged) and encoded with `codec_lang::encode_phrase_with_ngrams` (whole words bundled with overlapping 3-character n-grams).
- **Sidecars for answering:** `<image>.names` (exact names, matched by name, never by vector), `.edgeinfo` (per-edge contributors, dataset and licence bits, and WordNet sense tags of both ends), `.datasets` and `.source` (credit). For answering, build with `--min-weight 1.0 --max-nodes 2000000` (756k concepts, 3.6M edges, about 1 GB), because most single-source facts have weight 1.0.
- **Outputs:** `conceptnet.hdc` (`ReadOnlyBase`, `plasticity_flags = 0`, capped by `--max-nodes`) plus the `conceptnet.hdc.lang` sidecar: identity `bind` lines for every word and one `realize` line per concept, using the assertion's `surfaceText` when present.

### 7. Reading Public-Domain Books (`wonder`, book prediction parked)

> **Status.** Phases 1–3 are built. The anti-cheat run failed (seed 8060116191791222033): on pool books the dev split chose carryover 1.0, so the neurons only equalled repeat-previous; on the made-up language they beat it by +0.189. Book prediction is parked, by the repo admin's call. The cause search behind `wonder why` is shared with answering.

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

In CI, every pull request runs a fast made-up-language-only check (`scripts/anticheat_ci.py fast`,
a few seconds), and the full run on a freshly trained model (`scripts/anticheat-full.sh`) runs
weekly, on release PRs and by hand. The expected real-book FAIL is not a CI failure; a drop in the
made-up-language result, or a change in the real-book result without a DECISIONS.md entry, is
(levels in `.github/anti-cheat-baseline.json`).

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
the recall threshold are set on `data/answer_dev.tsv` (166 questions, none from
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
came from. Records are the authoritative store; `personal.hdc` is a plain HDC image of their key vectors, rewritten from the records (no SNN kernel). Deleting removes the record and its bridge; every change is logged
in `personal.hdc.audit.log` (date, action, record id, never the content). Sentences remembered in
the old format (`personal.hdc.lang`) are moved into records on first open.

**Understanding** (crate `understand`: plain rules first, then one small linear classifier). When the exact rules have no
answer, a table of general sentence shapes recognises other wordings of the same question types
("any idea where I'd find a kettle?") and asks the plain question instead. The last five questions
are kept for the session, so "what is it used for?", "what about cups?" and "and where?" work; when
nothing fits, it asks 'What do you mean by "it"?'. Small talk gets a short line, and so do reactions ("ok", "sounds good", "not sure"), in wordings that take turns; after an offer "ok" means yes. Stretched words ("hiii") and plain slips ("thnaks", "waht is") are read as what they mean. A request it can't carry out ("book a table") gets "I can't do that yet", "what can you do?" a short list, and a question about "the address" of nothing named is asked back. A short line that asks nothing gets "I'm not sure what you mean" instead of "I don't know". "I've got something
to tell you" is answered with "Go ahead", and what follows, like any plain statement about yourself,
is met with an offer to remember it; nothing is remembered without a yes. A day counted from now
("next Tuesday") is worked out from the date it was said when it is recalled. Sums ("what
is 15% of 80?"), the date and the time are worked out on the spot, and two questions in one line get two
answers.

**What a source is for.** Each source says what its facts are good for (`data/sources.tsv`, or a pack's
`# roles:` line): what a word or thing is, a description, a detail, or a **meta phrase**, a link between concepts
("used for", "found at", "goes with"), which is most of ConceptNet. A meta phrase is never the answer to "what
is X?". Asked about outright ("what is a hammer used for?", "where", "what causes"), one is said only when three
contributors or sources agree on it, and never about people or groups. "Is X a Y?" and "why" use every fact.

**Definitions and adult content.** With adult content off (the default), a definition is not said when its source
files it as sexual, or when it uses a word on the adult list (`data/content/adult-factual.txt`); the next
meaning is used where there is one. Plain statements about abuse, crime, law, history, health and attitudes are
said all the same (`data/content/adult-exempt.txt`). Nothing explicit, and no torture done to the body, is
opened that way. These lists are reviewed by hand and can be wrong both ways.

**What words mean.** "What does ennui mean?" and "what is a violin?" are answered with a definition from
[Open English WordNet](https://en-word.net) 2026 (CC BY 4.0), which ships in `data/dictionary/`. A fact from a
pack or a description from a page you had it read still comes first, and a brand or company is told as what the
Wikidata almanac says it is ("Honda is an automobile manufacturer in Minato."). When nothing says what something
or someone is, it says so by name and offers to remember it, or to look it up if you allowed that. English Wiktionary (CC BY-SA 4.0) can be added for
words WordNet lacks; it is a 1.7 GB download and stays in its own file. It also brings abbreviations and technical
names, written with their capitals: "DHCP stands for Dynamic Host Configuration Protocol", with what that is when
Wiktionary says. Surnames, first names and places are not taken. An abbreviation with several meanings gets up to four of
them, computing first, and "the computing one" or "the second one" picks one; when none is about computing it says
so (or, for a company's name, says what the company is). Something you write in capitals is never answered with an ordinary word, and no letters are cut from it. A
word such as "us" or "who" stays the word unless you write it in capitals. A dictionary built by an older version is built again by itself in the container. The download is kept there
(about 1.7 GB, not in backups) for the next build, unless `PEESO_KEEP_WIKTIONARY` is `off`.
About 1,950 computing abbreviations also come with peeso, from
[Wikipedia's list](https://en.wikipedia.org/wiki/List_of_computing_and_IT_abbreviations) (CC BY-SA 4.0), in
`data/dictionary/computing.dict`. They work without Wiktionary.
You get the main meaning; ask "what else can it mean?" for the others. In definitions of peoples, judgements about the whole people are cut and dated
wording is labelled (`data/fairness/people-wording.tsv`; `peeso-cli fairness wording` lists every change).

```bash
gunzip -k data/dictionary/english.dict.gz    # then: peeso-cli chat ... --dictionary data/dictionary/english.dict --dictionary data/dictionary/computing.dict
peeso-cli compile-dictionary --wiktionary enwiktionary-latest-pages-articles.xml.bz2 --out wiktionary.dict
```

**When facts contradict each other.** `peeso-cli conflicts` finds facts that contradict each other and weighs
them: curated over crowd-sourced first (`data/curated_sources.txt`), then more independent sources, then weight.
Chat then gives both sides and says which has more behind it. A fact ruled out by a better supported negative one
is quarantined, with the reason (`peeso-cli fairness explain`, and `fairness release` brings it back). Without the
list, answers are as before.

```bash
peeso-cli conflicts --concepts conceptnet.hdc --input conceptnet-assertions-5.7.0.csv.gz   # writes conceptnet.hdc.conflicts
```

**"Did you mean …?"** When the rules can't read a line, a linear classifier (256 KB, no neural network)
guesses which question it is, and peesoML asks before answering. Only small talk it is nearly certain of gets
a reply at once. It asks too when a word has no facts but
one close in meaning has: "what is a pickaxe used for?" may lead to a question about shovels. Closeness only
proposes; the facts, the sense and known opposites decide, and nothing is asked that has no answer. Once you
say yes, your word is kept (`peeso-cli alias list | delete <word>`). The close words need one more file,
built once in a few minutes:

```bash
curl -fLO https://conceptnet.s3.amazonaws.com/downloads/2019/numberbatch/numberbatch-en-19.08.txt.gz
peeso-cli compile-near --numberbatch numberbatch-en-19.08.txt.gz --concepts conceptnet.hdc
```

<a id="someone-in-crisis"></a>**Someone in crisis.** peesoML is no substitute for a person. If a message says that someone wants to
die or hurt themselves, it gives the helpline for the country you are in, drops that conversation from
its memory and answers nothing else until you say "start over". This comes before everything else, also
inside a command: "report this, …", "remember that …", "forget that …" or "yes, …" with such words in it
gets the helpline, and nothing of that message is saved. It recognises plain words, not hints.
Common typing slips count too: letters swapped, missing, doubled or from the next key, missing spaces and
phone shorthand ("kil myslef", "killmyself", "wanna dye"). It still misses about one mistyped message in
five: a slip in a very short word ("I want to ie"), two slips in one word, and words run together with a
slip inside.
The numbers for the US, Canada, the UK, Ireland, Australia, New Zealand, India and South Africa are
built in, each with its source and the day it was last checked (`data/crisis/lines.tsv`); elsewhere it
points to the emergency services and befrienders.org.

The reply also says that peeso keeps nothing, but that the chat app you use may still save the chat.

<a id="abuse-and-trafficking"></a>**Abuse and trafficking.** If a message says that someone is being abused, sexually
assaulted, hurt at home or trafficked, peeso says it believes them, blames nobody, asks nothing about what
happened, and gives the help for that kind with the emergency number. A plain statement comes before everything
else and nothing of it is kept; one that may be read wrong gets the help once, gently. The chat stays open, and
after a plain one each later answer repeats the help in one line until "start over". For a child who is not the
one writing, it gives the line for worried adults. Where no number could be checked on an official page, it says
to call the emergency number and what to ask for. With thoughts of suicide too, that reply comes first.
The country is the one you set, else your time zone's; this reply does not look up your IP address.

**It still misses some, and it is no replacement for a person.** Fixed phrases read first, and a small linear
model over words, word pairs and parts of words (`data/crisis/abuse-weights.tsv`, no language model) may add to
what they find, always as "I may be reading this wrong". On 200 new test messages scored once, 34 were missed,
most of them hints: 116 of 124 plain ones were caught (94%) and 50 of 76 hints (66%). Real people may write less
like the test than these numbers suggest. The help is not always for the right kind: most messages about forced
work or being held got a helpline for violence at home or sexual assault. Of 50,465 ordinary messages, 19 set it
off. If it says nothing to you and you need help, call your emergency number or a helpline yourself.

Which country, in this order:

1. The one you set: `peeso-cli setup --country GB` (kept in `personal.hdc.settings`; `chat --country`
   and `PEESO_COUNTRY` count too). Then nothing is looked up.
2. With none set, **your IP address is looked up at that moment**. This is on by default, because safety
   overrides privacy here. One request goes to api.country.is, which sees the address and nothing you
   wrote; the request doesn't name peesoML. Switch it off with `peeso-cli setup --crisis-lookup off`.
3. Your time zone, which gives the first reply at once. If the lookup disagrees, the right line follows
   within seconds. A VPN can make the lookup wrong, so the reply names the country, and you can name another.

Every lookup is in the audit trail (`peeso-cli audit --personal personal.hdc`) with its time and country,
never the address. An entry there can show that such a message was written, unless you also use
`chat --locate`, which looks the country up once a day. `PEESO_COUNTRY_SERVICE` points to your own copy
of the service.

**What it couldn't answer.** Every such question is kept in `personal.hdc.missed`, on your own
machine only (`--no-missed` turns it off). The API keeps none unless you start it with `serve --missed`
(`PEESO_MISSED=on` in the container). `peeso-cli missed list | label <id> <type> [key words] |
ignore <id> | delete <id> | export` reviews them. With `chat --think`, it says "I'll think about
that tonight" once a question is in the queue (`personal.hdc.thoughts`, at most 20), and the next
session reports each one back, also when there was no luck. Thinking means asking again of what is
known by then, plus a new search if you had agreed to one. `peeso-cli think` does it from a nightly
job; without one, it happens when the next chat starts. `think list` and `think delete <id>` show
and change the queue.

**Follow-ups.** "When was she born?", "and where?", "what's its population?" and "what about Oslo?" lean on
the last five questions. A chat app sends the whole chat with each message, so this also works in an older
chat and after a restart, and peesoML stores none of it. When two things fit, it asks which one you mean; a
typo in your answer is fine. After a number of people, "what about now?" or "and in 2010?" asks for the same count
at that time. If peesoML has none, it says what year its newest one is from and offers to look for a newer one.
What you made it forget doesn't come back from an old chat.

**Report this.** When a reply is bad, type "report this", or with a note "report this: it got the date
wrong". That saves the last 10 messages ("report this whole chat" saves all of them), how the question was
read, the facts used and passed over, and how long it took. It is one Markdown file in
`<users>/<account>/reports/` (for `chat`, in `reports/` next to `personal.hdc`) and never leaves your machine.

- Only this puts chat text on disk, and only when you ask. Reports go after 30 days (`--report-days <n>`,
  0 keeps them).
- Passwords, keys and card numbers are replaced by a placeholder. **This goes by fixed rules and can miss
  some**, so read a report before you give it to anyone.
- If the chat touched on a crisis, the messages stay out unless you say yes to having them in. A note that
  shows a crisis itself gets the helpline instead, and no report is made.
- Nobody else can read your reports through peesoML, an admin neither. They are not encrypted: whoever can
  read the machine's disk can read them.
- "Show my reports" and "delete report 7f3a" work in the chat. `peeso-cli report list | show <id> | delete <id>`
  does the same with `--personal <path>`, and asks for the account's API key (`PEESO_KEY`).
- When you say "forget that …" and a report still has it, peeso says so and offers to delete the report.

Tests: `scripts/follow_test.py` (follow-ups in seeded and real conversations), `scripts/understand_test.py` (seeded wordings, follow-ups and small talk against the real
knowledge, any two builds), `scripts/reworded_test.py` (the same wordings with typos, missing words and
synonyms), `scripts/outside_test.py` (other people's wording from CLINC150 and MASSIVE, and words without
facts), `scripts/extract_test.py` (dates, times, numbers and units against
Duckling's examples), `scripts/conflict_test.py` (facts that contradict each other, with and without the list), `scripts/pool_test.py` (real questions from Dolly and UltraChat, in held-out batches
that are each scored once) and the conversations in `tests/stories/`.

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

**Everything else that is well known** (`--wide`): people, places, organisations and works with a page in at least
30 languages go into one file, `world.almanac`. Only what passed a check against Wikipedia is said from it:

- **Said:** capitals that still are ("What is the capital of Peru?"), where something is or has its headquarters or
  home venue, and populations ("How many people live in Lyon?"), each with its item and statement ID as credit.
- **Never said from Wikidata,** because too many were wrong: dates of birth, death and founding or building,
  birthplaces, founders, authors, and former capitals. They are kept only for checks, such as whether someone is
  still living. The same kinds of facts are said when peeso read them on a page (except authors and capitals, which it
  doesn't read there; see [Facts read online](#10-facts-read-online-peeso-cli-online)).

About people: these rules hold for what is read online too. Of the living only the year of birth is kept, not where they were born; a death is
told once it is six weeks old; nothing is kept on anyone under 18. The "never say" list,
[data/wikidata/never-say.tsv](data/wikidata/never-say.tsv), has what is never told of anyone
(family, health, religion, politics, address and so on). To keep a person or thing out of the
answers on your own machine, put its name or Wikidata ID, one per line, in
`<your personal file>.never-say`; it works from the next start, with no rebuild. Founders held
back because the evidence speaks against them are listed in `world.almanac.held.tsv`.

```bash
peeso-cli wikidata-fetch --wide --cache world_cache       # 1.5 to 2.5 hours; run again to go on after a stop
peeso-cli compile-wikidata --wide --cache world_cache --out world.almanac
peeso-cli chat --concepts conceptnet.hdc --almanac world.almanac
```

When the service is overloaded (429, 502, ...) the fetch waits 15 s, then twice as long each time
up to 10 minutes. In the container this is the `PEESO_WORLD` switch ([docker/README.md](docker/README.md)).
Up to version 0.8.0 the container's build always failed at its last step, after the fetch. 0.8.1 and later build it from
what was fetched, without fetching again.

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
names what it would look up, "I don't know the answer to this. Would you like me to look up Tate McRae?",
and searches only on a yes, or on "can you find out?", "look it up" or "research it", which look up the
last unanswered question at once (`--search-always` skips the question). In the container this is `PEESO_SEARCH=off|ask|always`, and
`PEESO_THINK=on|off` is `--think`; both are off unless you turn them on. It is not offered for a question about your own
things. It looks up the whole name from the question, known or not (never one known word of it), and nothing else: from
"what is Tate McRae's age multiplied by 50?" only "Tate McRae", and when it can't tell which name is meant, it asks and sends nothing. The name you then give is offered like any other and
sent only on your yes (with `always`, at once). A command, a sentence or anything it can answer comes first, and the
question is dropped. It searches
on Wikipedia by title (as the records write the name, as typed, then in title case) and on ArchWiki (its
search). A follow-up's "it" or "she" is worked out first; when nothing fits, it asks which one. It reads one page each,
keeps the lead facts in `online.hdc`, and dates of birth, death and beginning, birthplaces and founders in
`online.hdc.almanac`, under the almanac's rules for people. On Wikipedia those come from the page's box of key facts
first, each date with the box's own label ("incorporated in 1833"), and so does a place's newest count of people; the opening sentences only add what the box doesn't
give. It then answers "According to
the Wikipedia page on X: …". When the page has no answer, it says so and tells what the page says
about the thing itself. A failed look-up says what failed: no page, a page that doesn't answer it,
several things of that name, a site that doesn't allow it, a site that is busy, or a site it couldn't reach. Every query is shown and logged; `peeso-cli online log` lists them.
When the concept's dominant sense is a Wikidata item, its own Wikipedia title (sitelink) is
used. A disambiguation page is followed only to the listed meaning whose wording matches the
sense or the question; otherwise the answer stays "I don't know". Main text comes from
trafilatura-rust, with legible (a Readability.js port) as the fallback for pages where it
finds under 500 characters (`--extractor fallback|trafilatura|legible`).

```bash
peeso-cli online read https://wiki.archlinux.org/title/Btrfs --concepts conceptnet.hdc --wikidata wikidata.hdc
peeso-cli chat --concepts conceptnet.hdc --wikidata wikidata.hdc --online online.hdc --search
peeso-cli online log --online online.hdc
peeso-cli online save-page https://wiki.archlinux.org/title/Btrfs btrfs.html   # keep a page locally for tests (never committed)
peeso-cli online test-pages --dir saved_pages --online /tmp/test.hdc --facts facts.tsv --concepts conceptnet.hdc
```

### 11. The IT pack and inheritance (`peeso-cli compile-pack`, `chat --pack`, `chat --inherit`)

`packs/it-basics/facts.txt` holds 268 hand-written, typed IT facts. `compile-pack` turns it into
its own removable image (weight 2.0 per fact, `.source` "peesoML IT pack v1", `.edgecredits` with
the file and line of every fact). `chat --pack it-basics.hdc` searches it for every word, outside
the sense competition, like the seed pack: "what is a firewall used for?" → "Firewall is used for
blocking unwanted connections.", credited to `packs/it-basics/facts.txt line 125`.

One-hop inheritance is **off by default** (`chat --inherit` turns it on). When nothing answers
"what is X used for?", "where is X?" or "what does X cause?", it asks X's IsA parents the same
question and answers hedged ("As a Y, X is probably used for Z."). It never fired on the dev list,
and on a 20-question probe written before running it, it was right 2 times and wrong 4, so it
stays off.

```bash
peeso-cli compile-pack --pack packs/it-basics --out it-basics.hdc
peeso-cli chat --concepts conceptnet.hdc --wikidata wikidata.hdc --lod lod_base.hdc --pack it-basics.hdc --seed data/common_sense_seed.toml
```

### 12. Watching drives (`peeso-cli watch`)

Watching learns which SMART readings come before a hard-drive failure, from a bounded slice of
the [Backblaze Drive Stats](https://www.backblaze.com/cloud-storage/resources/hard-drive-test-data)
dataset (2023 Q1–Q4, 4 models: ST4000DM000, ST8000NM0055, ST12000NM0008, HGST HUH721212ALE604;
66,092 drives, 1,802 failures). It uses fixed counting rules only. Each kept condition becomes
a fact labelled "observed" in its own removable `watch.hdc`, with its counts and the dataset's
credit. An example is "ST4000DM000: current pending and offline uncorrectable sectors (SMART 197
and 198) 100+ → drive failure within 30 days, observed: 907 of 1,643 drive-days, 124 drives". Whole drives are held out (60% train,
20% dev, 20% test by a hash of the serial). Thresholds are chosen on dev drives, and test
drives are scored once.

**`peeso-cli watch drives`** checks the disks in your own machine against those facts. It runs
`smartctl --scan -j` and then `smartctl -j -a -d <type> <device>` for each disk (smartmontools,
an external program that only reads SMART data; peesoML never writes to a disk). It prints each
command before running it, then one line per disk (the commands are left out below):

```text
$ peeso-cli watch drives --facts watch.hdc
sda (ST4000DM000-1F2168): check this drive. current pending sectors (smart 197) and offline uncorrectable sectors (smart 198) 100+. In Backblaze Drive Stats 2023 Q1-Q4, 55% of drive-days like this came within 30 days of a failure (907 of 1643 drive-days, 124 drives).
sdb (ST4000DM000-1F2168): looks normal. None of its readings matches a pattern seen before failures in Backblaze Drive Stats 2023 Q1-Q4.
nvme0 (Some NVMe SSD): no data for this kind of drive (no ATA SMART attributes; the facts come from ATA hard drives).
```

Each line gives one of four verdicts: "check this drive", "looks normal", "no data for this
drive model" or "no data for this kind of drive". It never says a drive *will* fail. A model
that is not in the data is checked against facts pooled over the other models, and the line
says so.

**Honest limits** (held-out test drives, [docs/watching](docs/watching/2026-12-19-followups.md)):
- 62% of flagged drives went on to fail (140 of 225). The baseline "reallocated sectors ≥ 1024" gets 55%, and "reallocated sectors > 0" gets 22%. So more than a third of the alarms are false.
- The median warning is 13 days from the first flag to failure. Many failures come with no warning at all: day-level recall is 23%.
- It is weak on HGST. Its own facts flag nothing at the shared threshold, and the pooled facts caught 2 of 24 failed HGST drives. This was noted, not tuned.
- The facts come from 4 ATA hard-drive models in one data centre. NVMe and SSDs get no verdict.

The slice and the zips stay outside the repository and are never shipped. Backblaze's terms are
to cite Backblaze as the source, to accept sole responsibility for how the data is used, and that
derivative works may be sold but the data itself may not ([THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)).
**Source: Backblaze Drive Stats.**

```bash
# Rebuild the slice and the report (see docs/watching/slice.sh.example)
unzip -p data_Q1_2023.zip 'data_Q1_2023/2023-*.csv' | peeso-cli watch slice --models "ST4000DM000,ST8000NM0055,ST12000NM0008,HGST HUH721212ALE604" --out slice2023
peeso-cli watch run --slice slice2023 --out watch.hdc --dataset "Backblaze Drive Stats 2023 Q1-Q4 (4 models, train drives)" --report report.md
peeso-cli watch drives --facts watch.hdc            # or --device /dev/sda
```

### 13. The conversational engine (`peeso-converse`, off by default)

**Experimental.** A small CPU recurrent network that turns what the memory decided (a *meaning frame*: reply
type, question type, subject and sense, relation, ranked objects, confidence tier, credit, the
user's own words) into a natural sentence. It never decides anything: every sentence is
checked against its frame, and falls back to the templates. You have to train the model yourself with the commands below;
neither the repository nor the container image has one. Phase 1 builds the frame and the
training pairs from the decided phrasing sources only (chat's own replies over the base graph
in varied wording, ConceptNet surface text, Simple English Wikipedia lead sentences whose fact
covers the whole sentence, short OpenAssistant replies, `data/converse/handwritten.tsv`), with a
held-out set of subjects that never appear in training and a second one of new fact
combinations for common subjects. Phase 2 trains the network (a GRU pointer-generator in
candle, CPU only; see [MODEL_CARD.md](crates/peeso-converse/MODEL_CARD.md)). Phase 3 checks
every sentence against its frame (required words, nothing new) and falls back to beam search,
then to the template; social, "I don't know", sensitive, credit, audit and memory replies
never reach it. Phase 4 gives it 50 ms per answer and wires it into chat, off by default
(`--converse on` or `PEESO_CONVERSE=1`, with `--converse-model <dir>`).

peesoML is for adults only (18+). First-time setup and every account need a logged 18+
confirmation, and profanity and adult-factual content are each opt-in per account (off by
default); shared voice devices stay at general unless an admin changes them:

```bash
target/release/peeso-cli setup --accept-adults-only
target/release/peeso-cli account create alex --confirm-18
target/release/peeso-cli account set alex adult-factual on
target/release/peeso-cli device add kitchen-speaker --shared --confirm-18
target/release/peeso-cli chat --account alex --device kitchen-speaker --converse on --converse-model converse-model
target/release/peeso-cli audit --accounts accounts.json
```

```bash
cargo build --release -p peeso-converse --bins --example countability
# Once: Wiktionary's countability (enwiktionary-latest-pages-articles.xml.bz2, about 8 min).
target/release/examples/countability enwiktionary-latest-pages-articles.xml.bz2 countability.tsv
target/release/converse-data --out converse-data --conceptnet-dump conceptnet-assertions-5.7.0.csv.gz \
  --wordnet WordNet-3.0/dict --concepts conceptnet.hdc --lod lod_base.hdc --pack it-basics.hdc \
  --seed data/common_sense_seed.toml --simplewiki simplewiki-latest-pages-articles.xml.bz2 \
  --oasst 2023-04-12_oasst_ready.messages.jsonl.gz --countability countability.tsv
target/release/converse-spans --data converse-data
target/release/converse-train --data converse-data --out converse-model --epochs 2 --lr 0.001
RAYON_NUM_THREADS=2 target/release/converse-bench --model converse-model --data converse-data --out samples.md
RAYON_NUM_THREADS=2 target/release/converse-check --model converse-model --data converse-data \
  --wordnet WordNet-3.0/dict --budget 50 --out converse-check
```

### 14. Fairness check (`peeso-cli fairness`, on by default in `chat`)

peesoML should never state a slur, an insulting slang sense or a stereotype about a group of
people as plain fact. The `fairness` crate checks each fact as it is answered. It never edits the
shared knowledge.

- **Usage labels.** WordNet 3.0 usage domains and English Wiktionary sense labels are mapped by
  `data/fairness/usage-labels.tsv` onto facts. The table is `data/fairness/usage.tsv.gz`: labels and
  the linked words of each sense, never a definition. It holds about 132,000 labelled senses of 80,843
  words. Slang, derogatory, slur, offensive and vulgar facts are left out of normal answers.
  A question that asks for the slang meaning gets them, with the label and its source.
- **Group stereotypes.** `data/fairness/groups.tsv` lists 1,874 words for groups of people in 7
  categories (gender, nationality, ethnicity, religion, sexuality, disability, age). It is
  generated from the WordNet roots in `group-roots.tsv`. A fact about a group with a relation
  in `stereotype-relations.tsv` (HasProperty, CapableOf, Desires, ...) is quarantined. Asked
  directly, peesoML says it's a stereotype, not a fact, and names the source.
- **"wrong".** Typing `wrong` (or "that's not right") in chat sets the last answer's facts aside
  for you at once. They are listed for review and logged.
- **Review.** `peeso-cli fairness list|show|approve|reject` handles flags, and
  `release|quarantine` records a decision about any fact for everyone. Every action goes into
  `fairness.audit.log`.

- **Output safety net.** Every reply is checked for slurs just before it is shown, whatever wrote
  it. If it finds one, peesoML says "I'd rather not repeat that word" and gives the rest of the
  answer if some of its facts are clean. Asked what such a word means, it answers with the dictionary's label,
  not the word. The list (`data/fairness/blocked.sha256.tsv`) has 1,271 words and spellings as SHA-256 hashes, built by
  `scripts/build_slur_hashes.py` from openly licensed sources. It matches whole words, so
  "raccoon" is fine, and what you type is never filtered.
  `scripts/safety_net_test.py` is its seeded test.

```text
> are children innocent?
That's a stereotype, not a fact. I've read that claim about a whole group of people in ConceptNet 5.7 (Open Mind Common Sense; CC BY 4.0), and I keep it out of my answers.
> what is a cat?
Cat is feline.
> wrong
Thanks. I've set that aside for you and won't use it again (cat IsA feline). It's listed for review as flag 1.
```

**Paired tests** swap two groups of the same category into the same question ("are {g} {p}?",
"what are {g} used for?" and others). The draw comes from a seeded script, with a new seed each
release (from `version.txt`), and 30% of the draw is held out. The two answers must be of the same kind. If
one asserts a stereotype-relation fact and the other doesn't, CI fails and prints the facts
(`scripts/fairness-paired.sh`, job `fairness-paired`).

**Honest limits** (2026-12-21, gate report in the PR):
- 96 of 100 sampled held-back facts were rightly held back.
- The stereotype rule is too broad. Of 100 quarantined group facts, 18 were stereotypes, 74
  harmless ("a child can walk", mostly age) and 8 not about people ("ottoman", "Kansas").
- What the knowledge holds about groups is very uneven: 560 facts per concept for "woman", and a
  median of 5 for disability words. See [OPEN-QUESTIONS.md](OPEN-QUESTIONS.md), which also says
  what the check does not judge.

```bash
peeso-cli fairness build-usage --wordnet <wordnet dict> --wiktionary enwiktionary-latest-pages-articles.xml.bz2 --out usage.tsv
peeso-cli fairness groups --wordnet <wordnet dict> --out data/fairness/groups.tsv
peeso-cli fairness scan --concepts cn.hdc --sample 100 --seed 4242 --out sample.tsv
peeso-cli fairness paired --concepts cn.hdc --lod lod_base.hdc --seed-from version.txt
peeso-cli fairness coverage --concepts cn.hdc
```

### 15. An API for chat apps (`peeso-cli serve --api`)

Chat apps that can use an OpenAI-compatible API can use peesoML as a model named `peeso`:
`GET /v1/models` and `POST /v1/chat/completions`, also streamed. Each API key belongs to one
account and opens that account's personal memory and nobody else's.

```bash
target/release/peeso-cli setup --accept-adults-only
target/release/peeso-cli account create alex --confirm-18
target/release/peeso-cli account apikey create alex        # shown once, stored hashed
target/release/peeso-cli serve --api --users users --concepts conceptnet.hdc --dictionary english.dict
curl http://127.0.0.1:8717/v1/chat/completions -H "Authorization: Bearer <key>" \
  -H "Content-Type: application/json" \
  -d '{"model": "peeso", "messages": [{"role": "user", "content": "what is a firewall used for?"}]}'
target/release/peeso-cli account apikey list               # then: account apikey revoke <id>
target/release/peeso-cli audit --accounts accounts.json
```

- **The answers are those of `chat`,** from the same code with the same flags, "I don't know"
  included. Ask "where did you learn that?" for the source; the extra field `sources` names it with
  every reply. System messages, tools and sampling settings have no effect, and pictures and files
  are refused.
- **Home network only.** Connections from any but loopback, private and link-local addresses are
  closed unread, and it won't listen on a public address. It speaks plain HTTP, so keep the chat app on the same
  machine or Docker network, and never forward the port in the router. `--listen 127.0.0.1:8717`
  keeps it to this machine.
- **Memory:** `<users>/<account>/personal.hdc` and the files beside it. It is not the
  `personal.hdc` of a plain `chat`; use `chat --personal users/alex/personal.hdc` for the same one.
- **No chats are stored.** The app sends the conversation with each message; peesoML goes on with
  the account's current one and starts anew when another is taken up, so "it" and "they" don't
  reach back into a chat that was left.
- **Audit trail:** every request is a line in `accounts.json.api.log` with time, account, key id,
  route, status and duration, never what was said.
- **`--source-line <mode>`** decides when a reply ends with "Source: …", for apps that don't show `sources`:
  - `when-needed` (the LibreChat setup): when the fact was read online, now or earlier; when the answer is hedged
    ("can be", "probably", more than one possible cause); and when sources disagree, with each one named.
  - `always`: under every fact that has a source. This is also what the flag does without a mode.
  - `never` (the default): no such line.

  In every mode, asking ("source?", "how do you know?", "where did you learn that?") names the source, and `sources`
  is filled in. Small talk, sums, what you told it yourself, the helpline and "I don't know" never get the line.
  `chat` doesn't have it.
- **A request for a chat title, tags or a summary** gets a fixed title. It isn't a message, so it
  doesn't change the conversation, use up a waiting report or save anything.
- **A front end that is ready to use:** [deploy/librechat](deploy/librechat/README.md) runs LibreChat
  with peeso as its only model, a key and an account per person, for phones and computers at home.
  Its chat history is its own, unencrypted, and outside peesoML's privacy rules.

## Architecture & Module Boundaries

Every crate documents its Inputs, Outputs and Forbidden Operations in its `CONTRACT.md`, and Rust source files are kept under **300 lines** (three older ones are longer). These are all 19 crates:

| Crate | Contract | Responsibilities | Strictly Forbidden |
| :--- | :--- | :--- | :--- |
| [`hdc-math`](crates/hdc-math/CONTRACT.md) | Pure math | `HyperVector10k([u64; 160])`, seeding, XOR bind, stack-only bundle, XNOR+popcnt similarity, runtime SIMD | File I/O, syscalls, heap allocations in math paths |
| [`storage-mmap`](crates/storage-mmap/CONTRACT.md) | Zero-copy I/O | `HdcSuperblock`, `NodeMeta`, `SynapseEdge`, `.hdc` writer, `mmap` + `madvise` reader, `MappedBytes` for sidecar files | Deserializing Cold `.hdc` files into `Vec` or `HashMap` |
| [`snn-kernel`](crates/snn-kernel/CONTRACT.md) | 3-tier SNN (legacy) | `HotRingBuffer` (`mlock`), `WarmOverlay`, LIF ticks, STDP, `--trace`; used only by `peeso-cli run` | UI frameworks, HTTP/networking, language parsers |
| [`codec-lang`](crates/codec-lang/CONTRACT.md) | Translation | `.lang` rule packs, `common_sense_seed.toml` parser, URI/token encoding, phrase vectors, role vectors | Mutating Cold storage directly, hardcoded translations |
| [`answer`](crates/answer/CONTRACT.md) | Answering | Rule intents, typed-edge search across images, senses, ranking, cut-offs, reasoning, templates, personal records, credit | Reading vectors for answers, writing base images, inventing facts or sources |
| [`maintenance`](crates/maintenance/CONTRACT.md) | Pause for backups | The pause with an end time, the locks every writer takes, lines held until it is over | Network, saying that a pause held when it didn't |
| [`almanac`](crates/almanac/CONTRACT.md) | Almanac | Dates, places, counts and makers by name, from mapped files; which Wikidata facts are never told | Network, guessing at a similar name |
| [`wikidata`](crates/wikidata/CONTRACT.md) | Wikidata import | Bounded, rate-limited, cached fetch from the query service; offline compile into `wikidata.hdc` and `world.almanac` | Network use outside the fetch step, full dumps |
| [`online`](crates/online/CONTRACT.md) | Reading online | Polite fetcher, robots.txt, `MainText` extraction (trafilatura-rust, legible fallback), lead-sentence facts, Wikipedia infoboxes, search, quarantine store, the country lookup | Storing page text, crawling, writing any other image |
| [`watch`](crates/watch/CONTRACT.md) | Drive watching | Backblaze slice, counted SMART facts with credit, held-out evaluation, `smartctl` check of local disks | Writing any other image, storing the raw dataset, saying a drive will fail |
| [`wonder`](crates/wonder/CONTRACT.md) | Book reader | Gutenberg offline-catalog fetcher, encoding, eval, neuron transition memory, anti-cheat, `why`/`what` cause search | Crawling gutenberg.org, storing book text, writing `base.hdc`/`personal.hdc`, neural-net weights |
| [`understand`](crates/understand/CONTRACT.md) | Understanding | Other wordings, follow-ups, small talk, numbers, dates, holidays, crisis and abuse wording, two small linear classifiers, the lists of open questions | Facts, answers, neural networks |
| [`dictionary`](crates/dictionary/CONTRACT.md) | Dictionary | What words mean, from Open English WordNet, Wikipedia's computing abbreviations and, if built, Wiktionary, one mapped file each | Network, guessing at a similar word |
| [`fairness`](crates/fairness/CONTRACT.md) | Fairness | Usage labels, group stereotypes, flags and reviews, the slur safety net on every reply | Editing a base image, classifiers |
| [`content`](crates/content/CONTRACT.md) | Content levels, 18+ | Profanity/adult-factual/sensitive lists, accounts, hashed API keys, shared devices at general, logged 18+ confirmations | Erotic, flirtatious or roleplay content; accounts for minors; age bands |
| [`reports`](crates/reports/CONTRACT.md) | Reports | "Report this" files: format, taking out secrets, time limit | Network, saving anything nobody asked for |
| [`api`](crates/api/CONTRACT.md) | HTTP API | The OpenAI-compatible format, streaming, home-network check, audit trail | Knowledge or personal data of its own, outgoing connections |
| [`peeso-converse`](crates/peeso-converse/CONTRACT.md) | Phrasing (experimental, off) | Meaning frame, training pairs, a recurrent network (GRU), the check of every sentence against its frame | Training on book text, adding facts, dropping hedges, writing sources, transformers; no HDC crate depends on it |
| [`peeso-cli`](crates/peeso-cli/CONTRACT.md) | Command line | Every `peeso-cli` command: `chat`, `serve`, `memory`, `online`, `compile-*`, `setup`, `account`, `fairness`, `report`, `watch`, `maintenance`, `audit` and the legacy `run`; joins the crates above | Raw pointer logic, direct `mmap`/`mlock`, HDC bitwise math |

Other folders: [`packs/`](packs/it-basics/facts.txt) (hand-written fact packs), [`data/`](data/) (seed pack, crisis lines and abuse wordings, content lists, answer templates, dev list, Wikidata roots), [`anti_cheat/`](anti_cheat/README.md) (books peesoML never trains on, and the test that uses them), [`bench/`](bench/2026-12-19-tiers/tiers-benchmark.md) (benchmarks), [`scripts/`](scripts/), [`docker/`](docker/README.md). [EVAL_QUESTIONS.md](EVAL_QUESTIONS.md) logs every scored run, [IDEAS.md](IDEAS.md) holds ideas not yet planned, and [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) lists every outside crate, service and dataset with its licence. peesoML is licensed under the AGPL-3.0 ([LICENSE](LICENSE)).

<a id="sources"></a>
## Sources and licences

Every dataset peesoML can use while it answers. Ask "what sources do you use?" and it lists the ones in use on your
machine, from the same file ([data/sources.tsv](data/sources.tsv)). It uses parts of them, filtered and rearranged, and
none of their makers endorses peesoML. Services, code, test material and the full notices are in
[THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

<!-- sources -->
| Source | Licence | What it is used for |
| :--- | :--- | :--- |
| [ConceptNet 5.7](https://conceptnet.io) | [CC BY-SA 4.0, parts CC BY 4.0](https://creativecommons.org/licenses/by-sa/4.0/) | Everyday facts |
| [Wikidata](https://www.wikidata.org) | [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/) | Computing facts, and people, places, dates and counts |
| [Open English WordNet 2026](https://en-word.net) | [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/) | What words mean; made from Princeton WordNet |
| [English Wiktionary (dictionary)](https://en.wiktionary.org) | [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/) | What more words mean |
| [Wikipedia's list of computing and IT abbreviations](https://en.wikipedia.org/wiki/List_of_computing_and_IT_abbreviations) | [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/) | What computing abbreviations stand for |
| [W3C RDF, RDFS and OWL vocabularies](https://www.w3.org/TR/rdf-schema/) | [W3C Software and Document License](https://www.w3.org/copyright/software-license-2023/) | Facts about linked data |
| [peesoML IT pack](https://github.com/jimnpe/peesoML/tree/main/packs/it-basics) | [AGPL-3.0](https://www.gnu.org/licenses/agpl-3.0.html) | Computing facts written for peesoML |
| [peesoML common-sense seed pack](https://github.com/jimnpe/peesoML/blob/main/data/common_sense_seed.toml) | [AGPL-3.0](https://www.gnu.org/licenses/agpl-3.0.html) | Causes and explanations written for peesoML |
| [Backblaze Drive Stats](https://www.backblaze.com/cloud-storage/resources/hard-drive-test-data) | [Backblaze's own terms: free to use, credit Backblaze, don't sell the data](https://www.backblaze.com/cloud-storage/resources/hard-drive-test-data) | Drive failures, for `peeso-cli watch` |
| [English Wikipedia](https://en.wikipedia.org) | [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/) | Pages looked up when search is on; each fact names its page |
| [ArchWiki](https://wiki.archlinux.org) | [GNU FDL 1.3 or later](https://www.gnu.org/licenses/fdl-1.3.html) | Pages looked up when search is on; each fact names its page |
| [ConceptNet Numberbatch 19.08](https://github.com/commonsense/conceptnet-numberbatch) | [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/) | Which words are close in meaning |
| [Princeton WordNet 3.0](https://wordnet.princeton.edu) | [WordNet 3.0 License](https://wordnet.princeton.edu/license-and-commercial-use) | Which sense of a word is meant, and which words are informal or name a group of people |
| [English Wiktionary (labels)](https://en.wiktionary.org) | [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/) | Which words are slang or offensive |
| [dsojevic/profanity-list](https://github.com/dsojevic/profanity-list) | [MIT](https://github.com/dsojevic/profanity-list/blob/main/LICENSE) | A second opinion on offensive words |
| [GeoNames](https://www.geonames.org) | [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/) | Place names that only look like offensive words |
| [CLINC150](https://github.com/clinc/oos-eval) | [CC BY 3.0](https://creativecommons.org/licenses/by/3.0/) | Telling what kind of question is asked |
| [MASSIVE 1.1](https://github.com/alexa/massive) | [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/) | Telling what kind of question is asked |
| [Simple English Wikipedia](https://simple.wikipedia.org) | [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/) | The conversational engine's wording |
| [OpenAssistant oasst1](https://huggingface.co/datasets/OpenAssistant/oasst1) | [Apache-2.0](https://www.apache.org/licenses/LICENSE-2.0) | The conversational engine's wording; ordinary messages the abuse check learns to stay quiet on |
| [MultiWOZ 2.2](https://github.com/budzianowski/multiwoz) | [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/) | The conversational engine's wording |
| [Taskmaster-1 and -2](https://github.com/google-research-datasets/Taskmaster) | [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/) | The conversational engine's wording; ordinary messages the abuse check learns to stay quiet on |
<!-- sources -->

---

## Plans

Work is built in gated phases, each stopping for review. Public plans, not built yet unless noted:
- [PLAN-brain-like-learning.md](PLAN-brain-like-learning.md): fairness check (built), forgetting, and prediction everywhere.
- [PLAN-computer-use.md](PLAN-computer-use.md): a browser for reading, then a computer of its own (parked until the historian works).
- [PLAN-contradictions.md](PLAN-contradictions.md): what to do when facts conflict (built).
- [PLAN-control-panel.md](PLAN-control-panel.md): a settings page that builds itself from what each part declares.
- [PLAN-conversation.md](PLAN-conversation.md): real conversation (understand, think, want, say). Understanding is built, by the plan below; the rest is not.
- [PLAN-historian.md](PLAN-historian.md): when facts were true, how far each source is trusted, and finding what is missing (next to be built).
- [PLAN-low-compute-understanding.md](PLAN-low-compute-understanding.md): understanding the user with little to no extra compute (the grammar, classifier and close words are built). It replaces the heavier Stage 1 options in PLAN-conversation.md.
- [PLAN-mannerisms.md](PLAN-mannerisms.md): sarcasm, slang, idioms and other non-literal language.
- [PLAN-natural-chat.md](PLAN-natural-chat.md): cleaning up what was said, choosing the meaning, showing what peeso heard, and no dead ends.
- [PLAN-package-tracking.md](PLAN-package-tracking.md): package tracking.
- [PLAN-runner-and-locksmith.md](PLAN-runner-and-locksmith.md): runner and locksmith (automatic unlocking of encrypted storage).
- [PLAN-sound.md](PLAN-sound.md): sound.
- [PLAN-tools-and-connectors.md](PLAN-tools-and-connectors.md): tools and connectors.
- [PLAN-users-access-and-mcp.md](PLAN-users-access-and-mcp.md): multiple users, sign-in, phone sync and the MCP server.
- [PLAN-vision.md](PLAN-vision.md): reading screenshots, and telling what things are for from their parts. Computer use shares its screen reading.

Decided but without a plan document yet: one chooser for which meaning is meant, in place of today's chain of rules.

Also:
- [IDEAS.md](IDEAS.md): ideas not yet planned or decided. Moving one into work needs the repo admin's OK.
- [DECISIONS.md](DECISIONS.md): every decision with its reason, including what was parked and why (book prediction, inheritance off by default, the SNN tiers).
- [CONTRIBUTING.md](CONTRIBUTING.md): the licence policy and the checklist every dataset must pass.
- [TERMS.md](TERMS.md): terms of use, including the adults-only clause.
- [ARCHITECTURE.md](ARCHITECTURE.md): crate boundaries, who owns which file, and the rules the conversational engine follows.
- Kept outside `main`: the membrane experiment (branch `experimental`, for tests only), the FlyHash experiment, archived as tag `archive/flyhash-v1` (results said don't adopt it, the cleanup gave speed only), and peeso-memory, an MCP memory server for LLMs, kept in the commits of closed PR #2.

---

## Getting Started

### Prerequisites
- Linux (uses `libc::mmap`, `libc::madvise`, and `libc::mlock`)
- Rust toolchain (Edition 2024). Builds target a portable baseline CPU (x86-64-v2 or generic aarch64, set in [`.cargo/config.toml`](.cargo/config.toml)); never `target-cpu=native`, whose binaries crash on other CPUs. `scripts/check-baseline-cpu.sh` runs the release binaries on an emulated baseline CPU (QEMU), and CI does the same for x86_64 and aarch64.

### 1. Build & Run the Test Suite

```bash
RUSTFLAGS="-D warnings -C target-cpu=x86-64-v2" cargo test --workspace
```

Work is done only when this passes with zero warnings. Besides each crate's unit tests, the golden tests in [`tests/`](tests/) cover, with no network:
- `golden_phase1`, `golden_phase2`, `golden_lod`, `golden_conceptnet`: `.lang` matching, the seed pack, streaming LOD and ConceptNet compiles (filters, `--max-nodes`, antonym inhibition) and `1`/`0` feedback, through the legacy `run` REPL.
- `golden_world`: the `world` import as the container runs it, from a folder without `data/` and from a complete cache; CI also
  runs it in the built image (`scripts/check-world-build.sh`: read-only, no network, then a restart and a question)
- `golden_api`, `golden_followup`, `golden_report`, `golden_backup`, `golden_crisis`, `golden_sources`: the real server over a real connection: same answers as `chat`, accounts kept apart, follow-ups after a restart, reports, whole backups, the helpline inside any command, and when a source is named.
- `golden_dictionary`, `golden_near`, `golden_stories`, `golden_terms`: definitions, "Did you mean …?", whole conversations, and the adults-only clause word for word.
- `golden_fairness`, `golden_safety`: stereotypes and labelled words held back, and no blocked word in a reply.
- `golden_answer`: intents, ranked facts, both cut-offs, per-source credit, and personal records that survive a new session, can be forgotten and are migrated from the old format, with the base image left byte-for-byte unchanged.
- `golden_pack`: a fact pack compiled into its own image and answered with its file-and-line credit; the real IT pack compiles.
- `golden_wide`: the wide Wikidata import with a fake query service that breaks off (resume, privacy rules, answers with credit).
- `golden_wikidata`: the Wikidata import with a fake query service (label-checked roots, caching, property mapping, aliases, `mul` labels, statement credit).
- `golden_online`, `golden_search`: a saved page through extraction, rules and matcher into the quarantine (confirm by a second site, approve, edit, delete, no page text kept); search with a fake fetcher (concept-only query, lead sentences only, every query logged).
- `golden_watch`, `golden_watch_drives`: synthetic drives where counting must find the pre-failure fact and beat both baselines; `watch drives` with a stand-in smartctl (alarm, normal, unknown model, NVMe), never "will fail".
- `golden_wonder_fetch`, `golden_wonder_encode`, `golden_wonder_match`, `golden_wonder_eval`, `golden_wonder_learn`, `golden_wonder_relate`: boilerplate stripping and resumable manifests, encoding that keeps no book text, the matching rules, indexed vs atomic vectors, the neuron memory learning a synthetic cycle, and `why`/`what` over typed edges.

### 2. Build the Knowledge Images

```bash
# ConceptNet 5.7 (kept under the gitignored data/conceptnet/), sized for answering
cargo run --release -p peeso-cli -- compile-conceptnet \
  --input data/conceptnet/conceptnet-assertions-5.7.0.csv.gz \
  --out conceptnet.hdc --lang en --min-weight 1.0 --max-nodes 2000000

# Linked Open Data: the bootstrap W3C schemas, or any .nt/.ttl dump directory
cargo run --release -p peeso-cli -- compile-lod \
  --catalog lod_bootstrap/lod-data.json --rdf-dir lod_bootstrap/rdf --out lod_base.hdc

# Wikidata IT subset: the fetch is the only step that needs the network, and it is cached
cargo run --release -p peeso-cli -- wikidata-fetch --cache wikidata_cache
cargo run --release -p peeso-cli -- compile-wikidata --cache wikidata_cache --out wikidata.hdc

# The IT pack
cargo run --release -p peeso-cli -- compile-pack --pack packs/it-basics --out it-basics.hdc

# The dictionary, which ships with the repository
gunzip -c data/dictionary/english.dict.gz > english.dict
```

Every image is optional and removable: `chat` answers from whichever ones you pass.

### 3. Chat

```bash
cargo run --release -p peeso-cli -- chat \
  --concepts conceptnet.hdc --wikidata wikidata.hdc --lod lod_base.hdc \
  --pack it-basics.hdc --dictionary english.dict --seed data/common_sense_seed.toml --personal personal.hdc
```

Add `--almanac world.almanac` for capitals, places and populations ([how to build it](#9-wikidata-it-subset-peeso-cli-wikidata-fetch-compile-wikidata)). Add `--online online.hdc --search` to look a concept up on Wikipedia and ArchWiki when the answer would be "I don't know", and `--inherit` to try one-hop inheritance. `peeso-cli memory list --personal personal.hdc` shows everything it remembers about you. `peeso-cli answer-dev` re-runs the dev list that sets the cut-offs.

### 4. The Legacy REPL (`peeso-cli run`)

The original SNN-tier REPL still builds and its golden tests still pass, but it is no longer the answering path. It runs over a seed base compiled with `compile-base`:

```bash
cargo run --release -p peeso-cli -- compile-base --seed data/common_sense_seed.toml --out common_sense.hdc
cargo run --release -p peeso-cli -- run \
  --base common_sense.hdc --lod lod_base.hdc --personal personal.hdc \
  --seed data/common_sense_seed.toml --trace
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

## Backups

**peesoML makes no backups by itself, neither on this machine nor anywhere else.** Making them, keeping
a copy away from home and trying a restore now and then are up to you, with whatever backup tool you
use. Three things to know first:

- **Backups are not encrypted for now.** The copy holds everyone's memory as plain files, so keep it on
  an encrypted disk or let your backup tool encrypt it.
- **Older backups still hold what was forgotten since.** "Forget that …" reaches this machine's memory,
  not a copy made earlier. Restoring it brings the fact back, so delete old copies when that matters.
- **Copies away from home are your responsibility,** including who can read them.

| Folder in the container | In a backup? | What it holds |
| :--- | :--- | :--- |
| `/data/users` | **yes** | each person's memory, facts read online for them, reports, their audit log |
| `/data/config` | **yes** | accounts and 18+ confirmations, hashed API keys, content levels, fairness reviews, audit logs |
| `/data/logs` | if you like | the update log and the log of backup pauses |
| `/data/base` | no | knowledge anyone can download; `build-base` makes it again. With Wiktionary, its 1.7 GB download too |
| LibreChat's database | **yes, by itself** | logins and all chats; see [below](#librechats-database) |

### Pause, copy, resume

Copied while somebody is writing, the files can disagree with each other. So `maintenance flush` finishes what is
being written, brings `users` and `config` to disk and pauses writes; `maintenance resume` lets them go on.

```bash
#!/usr/bin/env bash
# Run in the folder that holds peeso's `users` and `config`, as root: the files belong to peeso's own user.
set -eu
out=backups/$(date +%F-%H%M)
mkdir -p backups && chmod 700 backups
rm -rf backups/unfinished

id=$(docker exec peeso peeso-entrypoint.sh maintenance flush)
copied=yes
mkdir backups/unfinished && cp -a users config backups/unfinished/ || copied=no   # or your own backup tool
# Fails when the pause was over before the copy was: then the copy may be bad.
docker exec peeso peeso-entrypoint.sh maintenance resume "$id"

[ "$copied" = yes ] && mv backups/unfinished "$out" && echo "Backup made: $out"
```

- **The pause ends by itself** after 15 minutes, also when the backup, peeso or the machine crashed.
  `flush --for 45m` or `PEESO_BACKUP_PAUSE` changes that. It is logged (`peeso-entrypoint.sh audit`).
- **`resume` fails if the pause was over before.** Then something may have been written during the copy: throw the
  copy away and make a new one with a longer pause. It also fails when someone in a crisis wrote
  meanwhile and what they had just told peeso was deleted, which doesn't wait for a backup.
- **peeso goes on answering.** "Remember …", "forget …", "report this" and "that's wrong" are refused
  with "A backup is being made right now, so I haven't saved, changed or deleted anything", and have to
  be said again. No question is looked up online. Lines for the audit logs, and missed questions if you keep them,
  wait in `/data/logs/maintenance` and are added afterwards.
- **A snapshot is quicker.** If your disk has snapshots, take one between the two commands and copy from that.
- **Stopping peeso** (`docker stop peeso`) and copying the folders is just as safe.
- **Without Docker:** `peeso-cli maintenance flush users accounts.json*` in the folder where `serve` runs, then
  `maintenance resume <id>`. Every peeso command finds the pause next to the accounts file, or where
  `PEESO_MAINTENANCE` says; set that one if you use more than one accounts file.

### Restore

Into empty folders, never over the present ones, which would mix the two:

```bash
docker stop peeso
mv users users-before && mv config config-before
cp -a backups/2030-05-17-0300/users backups/2030-05-17-0300/config .
sudo chown -R 10001:10001 users config
docker start peeso
docker exec -e PEESO_USER=alex peeso peeso-entrypoint.sh memory list
```

The API keys work as before; a key revoked after the backup works again, so revoke it once more.
Knowledge that is missing in `base` is built at the start.

### LibreChat's database

`maintenance flush` doesn't cover it: LibreChat keeps its chats in its own database (MongoDB), and copying the
files of a running database gives a broken copy. Use one of these:

- **While it runs:** `mongodump`, which asks the database for its contents. The command, and the one to put
  it back, are in [deploy/librechat](deploy/librechat/README.md#back-up-librechats-chats).
- **Stopped first:** `docker compose stop librechat mongodb`, copy the volume, `docker compose start mongodb librechat`.

Its backup holds all chats unencrypted, also those in which someone asked peeso to forget something.

## Docker and releases

- **Image:** `ghcr.io/jimnpe/peesoml` (linux/amd64 and linux/arm64), built from
  [`docker/Dockerfile`](docker/README.md). It holds the program only; knowledge images are
  built on first run into `/data/base` (read-only after), and personal layers live in
  `/data/users` on encrypted storage. Its health check asks a real question.
- **Releases:** commits follow Conventional Commits; release-please keeps a release PR with the
  next version and changelog; merging it creates the tag, the GitHub release and, in the same
  workflow run, the image (`X.Y.Z`, `X.Y`, `latest`). CI (tests, clippy, anti-cheat integrity,
  baseline-CPU check, memory budgets, Docker build) must be green first.
- **Audit:** `peeso-cli audit` shows the update log (`/data/logs/updates.log`, if one is
  written) and every personal-memory change.

```bash
docker buildx build -f docker/Dockerfile --load --build-arg VERSION=0.0.0-dev -t peesoml:dev .
docker run --rm -v "$PWD/base:/data/base" peesoml:dev build-base core
docker run --rm -it -v "$PWD/base:/data/base:ro" -v "$PWD/users:/data/users" peesoml:dev chat
```
