# `peeso-memory` Crate Contract

## Inputs
- Facts and questions as plain text, from the CLI or from an MCP client over stdio (JSON-RPC 2.0).
- A data directory (`--dir`, `$PEESO_MEMORY_DIR`, or `~/.peeso-memory`).

## Outputs
- `memories.hdc`: Cold image (one node per memory, association synapses as `SynapseEdge`s), written with `storage-mmap` and read zero-copy through `HdcMmap`.
- `memories.jsonl`: append-only text journal (the words of each memory; forgotten text is purged on consolidation).
- `hot.json`: ids of the Hot working set, so a new session starts with it in mind.
- MCP tools: `remember`, `recall`, `forget`, `memory_stats`, `consolidate`.

## Forbidden Operations
- **No language model, transformer or neural network** in this crate. An LLM is only ever a client.
- Never returns a memory below `MATCH_THRESHOLD`: no match means "I don't know", never a guess.
- Never deserializes the Cold image's vectors into `Vec`/`HashMap` (only the id -> index map is built).
- No network listeners: stdio only, so memories stay on the user's machine.
