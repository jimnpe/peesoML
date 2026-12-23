# Model card: the conversational engine

The conversational engine turns a meaning frame (what peesoML's HDC memory has already decided) into one
sentence. It decides nothing, it is off by default, and every sentence it writes will be
checked against its frame before anyone sees it (Phase 3). Current model: `model-v7`.

## Model

| | |
|---|---|
| Type | Bidirectional GRU encoder, GRU decoder, dot attention over the frame, copy switch (pointer-generator). No transformer. |
| Size | `Config::small`: embeddings 256, encoder 256 per direction, decoder 512. 5,322,241 parameters with a 10,004-token vocabulary (21 MB of f32). |
| Library | candle 0.11.1 (`candle-core`, `candle-nn`; MIT OR Apache-2.0), CPU only, default features off. |
| Decoding | Greedy or beam search in test mode (deterministic); optional seeded low-temperature sampling. Frame tags are never said. |
| Weights | `model.safetensors` + `config.json` + `vocab.json` + `casing.json`, read-only, memory-mapped. Never updated from live chats. |

## Training data

Data build: `converse-data` run v4 (2026-12-21, 12,016 concepts asked, fixed seed, 13.1 min,
peak 552 MB). The pairs are kept outside the repository. No book text is used.

| Source | Licence | Before split | Train | Held-out (rare subjects) | Held-out (new combinations) |
|---|---|---|---|---|---|
| Generated from the base graph (chat's own frames, `data/converse/phrasing.lang`) | CC BY-SA 4.0 (ConceptNet 5.7; some assertions CC BY 4.0) | 105,874 | 94,476 | 7,547 | 973 |
| ConceptNet 5.7 surface text (formula sentences dropped, `data/converse/formulas.txt`) | CC BY-SA 4.0 / CC BY 4.0 per assertion | 37,247 | 32,731 | 2,939 | 129 |
| Simple English Wikipedia lead sentences (full fact match only, dump of 2026-12-02) | CC BY-SA 4.0 | 49,152 | 41,562 | 4,810 | 4 |
| OpenAssistant oasst1 short social replies (2023-04-12 ready export) | Apache-2.0 | 66 | 60 | 6 | 0 |
| Hand-written (`data/converse/handwritten.tsv`) | AGPL-3.0 (peesoML) | 66 | 60 | 4 | 2 |
| **Total** | | 192,405 | 168,889 | 15,306 | 1,108 |

Of these, 46,165 are yes/no ("is X Y?") pairs: 11,534 yes from facts, 30,693 "not that I
know of" from unrelated pairs, 8 no from opposites (training split).

Datasets used only for training are listed in this card and have no switch in the compose file.
None of the Phase 5 datasets (DECISIONS.md, 2026-12-23) is training data for any model so far
(oasst1, listed above, was already in use).

Dropped: 823 pairs on sensitive topics (`data/converse/sensitive.txt`), 6,521 training pairs
naming a held-out subject, 278 linking a held-out combination.

### One epoch

ConceptNet surface sentences are capped at 25% of an epoch; Simple Wikipedia pairs count
twice and hand-written pairs 20 times. Social replies (greetings, thanks, goodbyes) are left
out of training until there are at least 300 hand-written ones; until then chat picks a
hand-written line at random.

| Source | Per epoch | Share |
|---|---|---|
| Graph | 94,476 | 44.7% |
| Simple Wikipedia | 83,124 | 39.4% |
| ConceptNet surface | 32,731 | 15.5% |
| Hand-written | 860 | 0.4% |
| OpenAssistant | 0 | 0% (social, held back) |

### Held-out tests

- **Rare subjects:** subjects named by at most 30 pairs, 1 in 10 by hash, never seen in
  training (7,433 subjects).
- **New combinations:** subjects with at least 20 training pairs; 1 in 10 of their
  (relation, object) facts held out, with every training pair linking the same subject and
  object removed. The subject and the object both still appear in training.

## Training

Phase 2 model `model-v4` (2026-12-21): 2 epochs of 210,901 pairs (6,592 steps, batch 64,
AdamW lr 0.001 then 0.0005, gradient clip 1.0), 88 min on 4 CPU threads. Held-out loss per
word: rare subjects 0.139, new combinations 0.216. File 21.3 MB, loads in under 50 ms.
On 2 threads: greedy 15.6 ms median (p95 35 ms), beam 3 40 ms median (p95 94 ms, over the
50 ms budget); 25 MB extra memory. Rough signs on 400 held-out frames: 43% word for word the
reference, 86.5% say every frame name. Not yet checked for faithfulness (Phase 3), not used
by chat.

Capitals: the network writes lower-case tokens; names get their capitals from the frame,
the article table, or (names of two words or more) words Wikipedia writers capitalise
(`casing.json`).

Phase 4 model `model-v5` (2026-12-21): the same recipe on data v5, which drops every pair
with a profanity or adult-factual word as well as sensitive topics (1,553 pairs dropped in all; v4 dropped 1,046;
168,448 training pairs). 6,576 steps, 92 min on 4 threads. Held-out loss: rare subjects
0.139, new combinations 0.240 (v4: 0.216).

Model `model-v6` (2026-12-21): data v6 adds "can be" frames for weak property facts, names
in every reply, natural yes/no forms, and proper/mass tags from the name table
(`names.tsv`, kept beside the model). 6,574 steps, 98 min on 4 threads. Held-out loss 0.113
(rare subjects), 0.240 (new combinations). On the 50 ms gate: greedy 98.6% / 92.2%, template
1.4% / 7.8%, slowest answer 49.4 ms, wrong-subject passes 0, grammar flags 10 (v5: 98).

Model `model-v7` (2026-12-23): data v7 (167,583 training pairs) says actions after relations
as actions ("used for meeting new people"), takes articles from Wiktionary's countability, and
drops the "is for", "? That's" and "X because of Y" phrasings. 6,546 steps on 4 threads
(resumed from step 4,000 after a restart). Held-out loss 0.114 (rare subjects), 0.272 (new
combinations). Under the phrase-level check (`spans.tsv`, kept beside the model) at 50 ms:
greedy 99.1% / 89.7%, template 0.9% / 10.3%, slowest answer 48.9 ms, wrong-subject passes 0;
v6 under the same check: 99.1% / 84.4%. The model dir also holds `countability.tsv`.

## Faithfulness (Phase 3)

Every shown sentence passes the check (required words, nothing new, no added hedge,
negation, number or credit); otherwise beam 3, then chat's template. On 1,000 frames from each
held-out set: greedy passes 99.7% (rare subjects) and 94.5% (new combinations); template
fallback 0.3% and 2.8%.

## Phase 4 gate (model-v5, 50 ms per answer, 2 cores)

Greedy, then beam 3 only if the time left is at least 4 times what greedy took, else chat's
template; decoding stops 3 ms before the budget. Check without the concept matcher (as in
chat). On 1,000 frames from each held-out set: greedy shown 98.5% (rare) and 92.1% (new
combinations); template 1.5% and 7.9%; every answer under 50 ms (max 49.3 ms). Without the
budget, greedy would pass 99.4% and 95.7%. Chat with the engine on uses about 31 MB more
memory. The 20 questions keep the same facts and credit with it on and off.

## Limits

- Phrasing only. The facts, confidence, credit and whether to answer come from the HDC
  memory. Sentences that fail the faithfulness check are never shown (Phase 3).
- Never phrases "I don't know", sensitive replies, credit lines, or audit and memory
  commands.
- Never trained on profanity or sexual content; repeats a profanity or adult-factual word
  only when the frame has it and the account (and device) allows it.
- English only. The generated wording still has article and agreement mistakes, which the
  model learned ("A VCR is a one type of …").
- Seen in samples, to be caught by the check: dropped hedges ("A diamond can be blue." →
  "A diamond is blue."), wrong relation wording ("A bagpipes is a kind of best.").
- Never trained on social replies: it writes nonsense for them, so they must stay
  hand-written.
