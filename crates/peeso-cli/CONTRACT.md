# `peeso-cli` Crate Contract

## Inputs
- CLI subcommands and flags (`compile-base`, `compile-lod`, `compile-conceptnet --input ... --out ... [--lang] [--min-weight] [--max-nodes]`, `run --base ... [--lod ...]... --personal ... --trace`, `chat` / `answer-dev --concepts ... --personal ... [--templates] [--dev] [--no-senses] [--pack ...] [--inherit]`; chat also `[--converse on|off --converse-model <dir>] [--accounts accounts.json --account <name> --device <name>]` (the conversational engine, off by default, and the content gate); `setup --accept-adults-only`, `account create <name> --confirm-18 | --confirmed-by <admin>`, `account set|list`, `device add <name> --confirm-18 [--shared]`, `device set ... --by <admin>` (the `content` crate; every confirmation and level change is logged in `<accounts>.audit.log`, shown by `audit --accounts`); `run` is legacy (SNN tiers, retired for answering 2026-12-19) `memory list|search|show|edit|delete [--personal ...]` and `sense-ranks --wordnet <dict> --out <image>.senseranks`, which call the `answer` crate; `missed list|label|ignore|delete|export` and `think [list|delete]`, over the `understand` crate's two lists; `setup [--country] [--crisis-lookup on|off]`; `chat --country`, `--locate`, `--no-crisis-lookup`, `--search` (ask first), `--search-always`, `--think`, `--no-missed`; `audit [--updates <updates.log>] [--personal <personal.hdc>]` prints an update log and the personal audit log, read-only).
- Seed knowledge file path (`data/common_sense_seed.toml`) and LOD catalog (`lod-data.json`) + RDF dump directory (`.nt` / `.ttl`), and ConceptNet 5.7 assertion dumps (`.csv` or streamed `.csv.gz`).
- User terminal queries and interactive feedback signals (`1` = up/LTP, `0` = down/LTD, `Enter` = skip).

## Outputs
- `<image>.indexed.hdc` companion images (`index-concepts`, and by default after `compile-conceptnet`): same nodes, metadata and edges, random-indexing vectors from `codec-lang`. The atomic image is never modified.
- Compiled immutable 4 KB-aligned `base.hdc`, `lod_base.hdc`, and `conceptnet.hdc` (+ `.hdc.lang` sidecar; ConceptNet also `.hdc.names`, one `concept_id<TAB>name` line per node, `.hdc.source`, and `.hdc.edgeinfo` + `.hdc.datasets`: per edge the number of distinct contributors, the dataset and licence bits of every assertion merged into it, and the WordNet sense bits of both ends (first 64 sense tags); LOD also `.hdc.source` naming its dumps, licence "unknown" because the catalog has none) binary images (`ReadOnlyBase`, resting salience `0.10`, `plasticity_flags = 0`).
- Persistent plastic personal overlay `personal.hdc` updated via dopamine LTP / penalty LTD feedback.
- Interactive REPL responses querying the Common-Sense graph and any number of Cold LOD graphs (`--lod` is repeatable), with optional `--trace` diagnostics.

## Forbidden Operations
- **NO HDC bitwise math** (`bind`, `bundle`, `similarity`, `matching_bits`, bit shifts, or XOR/XNOR operations).
- **NO raw pointer logic** (`*const`, `*mut`, `unsafe` dereferences, or direct `mmap`/`mlock` syscalls).
- Must NEVER bypass `codec-lang`, `storage-mmap`, or `snn-kernel` public contracts or mutate `base.hdc` / `lod_base.hdc` / `conceptnet.hdc` at runtime.
