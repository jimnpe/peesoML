# peeso-memory: permanent memory for any LLM

`peeso-memory` gives an ordinary chat model (Claude, GPT, a local Llama, anything that speaks
[MCP](https://modelcontextprotocol.io)) a memory that survives between conversations, using
peesoML's hot / warm / cold tiers. The model itself is not changed and no model runs inside
peesoML: the LLM just calls `remember` and `recall` as tools, and everything is stored on your disk.

```text
LLM app ──MCP (stdio)──▶ peeso-memory
                          ├─ HOT   64 memories, 80 KiB, mlock-pinned   (checked first, ~1 µs)
                          ├─ WARM  RAM: spiking potentials + learned associations
                          └─ COLD  memories.hdc on disk, mmap'd zero-copy (all memories)
```

## How it works

- **remember** encodes the fact as a 10,240-bit hypervector (content words + 3-letter n-grams),
  writes its words to `memories.jsonl`, and it fires straight into **Hot**: just-learned things are
  in mind.
- **recall** checks Hot, then Warm, then Cold, and stops early once it has enough confident
  matches. Every recalled memory gets a spike of current (leaky integrate-and-fire); if it crosses
  threshold it is promoted to Hot, so the things you keep asking about get fast.
- **Associations**: memories asked for or mentioned close together get a Hebbian/STDP synapse.
  After a few times, recalling one fires the other too ("you asked about Japan, and your passport
  expires in October"). Only directly-asked memories learn, so associations can't feed themselves.
- **Consolidation** (like sleep): new memories and learned synapses are written into the Cold
  image. Runs automatically when the server exits, every 256 new memories, or on demand.
- **Honesty**: below similarity 0.53 nothing is returned. Unrelated memories score 0.50 ± 0.005,
  so the store says "no memory matches" instead of guessing. Matches under 0.58 are marked weak.

## Try it (no LLM needed)

```bash
cargo build --release -p peeso-memory
B=target/release/peeso-memory

$B remember "Jim's dog is named Biscuit"
$B remember "Jim's car is a blue Subaru Outback"
$B recall "what is my dog called"        # found, with its tier and timing
$B recall "stock portfolio"              # nothing: it doesn't guess
$B stats
$B bench                                 # 20,000 memories: cold scan vs hot hit
```

Or run [`demo.sh`](demo.sh), which does a two-session walkthrough in a throwaway folder.

## Plug it into an LLM

**Claude Code**

```bash
claude mcp add --scope user peeso-memory -- /full/path/to/target/release/peeso-memory
```

**Claude Desktop** (Settings → Developer → Edit Config, then restart):

```json
{ "mcpServers": { "peeso-memory": { "command": "/full/path/to/target/release/peeso-memory" } } }
```

**Any other MCP client** (Cursor, LM Studio with a local model, etc.): add a stdio server whose
command is the `peeso-memory` binary. Use `--dir PATH` (or `PEESO_MEMORY_DIR`) to keep separate
memory folders, e.g. one per friend.

The server sends the model instructions on connect: recall at the start of a conversation,
remember durable facts as short sentences, and say "I don't know" when recall finds nothing.

A good demo for friends: tell the model a few facts, quit the app completely, open a brand-new
conversation, and ask about them. Then run `peeso-memory stats` to show where each memory lives.

## Results (honest numbers)

`bench` on the cloud build machine (20,001 memories, 25 MiB cold image):

| Ask | Time | Vectors compared | Answer |
| --- | ---: | ---: | --- |
| First time (cold scan) | ~3,000 µs | 20,001 | correct |
| Second time (hot) | ~1 µs | 1 | correct |
| Unknown question | | | nothing returned |

Recall quality on 15 personal facts and 29 questions (`--exhaustive`, top 1):

- 15 of 23 answerable questions found the right fact; 16 of 23 in the top 3.
- 4 of 6 unanswerable questions correctly got nothing. The 2 false hits shared a word
  ("called", "favourite"); one was flagged as a weak match.
- Every miss was a question that shares no word with the fact ("what car do I drive" vs
  "drives a Subaru Outback", "travel plans" vs "visit Japan"). **Matching is by words, not
  meaning.** That's why the server tells the model to put category words in each fact and to
  retry with other wording. Wiring in the ConceptNet base graph to expand queries (car → Subaru)
  would be the peesoML way to close this gap.

## Limits

- One process at a time per memory folder (no file locking yet).
- The LLM provider still sees whatever memories are recalled into the conversation; the store
  itself never leaves your machine.
- Hot pinning needs `mlock` permission (`memlock` limit); without it Hot still works, unpinned.
