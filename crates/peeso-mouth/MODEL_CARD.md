# Model card: the mouth (stub)

The mouth turns a meaning frame (what peesoML's HDC memory has already decided) into one
sentence. It decides nothing, it is off by default, and every sentence it writes will be
checked against its frame before anyone sees it (Phase 3). This card is a stub. It is filled
in as each phase lands.

## Model

| | |
|---|---|
| Type | Bidirectional GRU encoder, GRU decoder, dot attention over the frame, copy switch (pointer-generator). No transformer. |
| Size | `Config::small`: embeddings 256, encoder 256 per direction, decoder 512. 5,322,241 parameters with a 10,004-token vocabulary (21 MB of f32). |
| Library | candle 0.11.1 (`candle-core`, `candle-nn`; MIT OR Apache-2.0), CPU only, default features off. |
| Decoding | Greedy or beam search in test mode (deterministic); optional seeded low-temperature sampling. Frame tags are never said. |
| Weights | `model.safetensors` + `config.json` + `vocab.json`, read-only, memory-mapped. Never updated from live chats. |

## Training data

Data build: `mouth-data` run v4 (2026-12-21, 12,016 concepts asked, fixed seed, 13.1 min,
peak 552 MB). The pairs are kept outside the repository. No book text is used.

| Source | Licence | Before split | Train | Held-out (rare subjects) | Held-out (new combinations) |
|---|---|---|---|---|---|
| Generated from the base graph (chat's own frames, `data/mouth/phrasing.lang`) | CC BY-SA 4.0 (ConceptNet 5.7; some assertions CC BY 4.0) | 105,874 | 94,476 | 7,547 | 973 |
| ConceptNet 5.7 surface text (formula sentences dropped, `data/mouth/formulas.txt`) | CC BY-SA 4.0 / CC BY 4.0 per assertion | 37,247 | 32,731 | 2,939 | 129 |
| Simple English Wikipedia lead sentences (full fact match only, dump of 2026-12-02) | CC BY-SA 4.0 | 49,152 | 41,562 | 4,810 | 4 |
| OpenAssistant oasst1 short social replies (2023-04-12 ready export) | Apache-2.0 | 66 | 60 | 6 | 0 |
| Hand-written (`data/mouth/handwritten.tsv`) | AGPL-3.0 (peesoML) | 66 | 60 | 4 | 2 |
| **Total** | | 192,405 | 168,889 | 15,306 | 1,108 |

Of these, 46,165 are yes/no ("is X Y?") pairs: 11,534 yes from facts, 30,693 "not that I
know of" from unrelated pairs, 8 no from opposites (training split).

Dropped: 823 pairs on sensitive topics (`data/mouth/sensitive.txt`), 6,521 training pairs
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

Phase 2: see `train.log` beside the weights and the Phase 2 report. CPU only.

## Limits

- Phrasing only. The facts, confidence, credit and whether to answer come from the HDC
  memory. Sentences that fail the faithfulness check are never shown (Phase 3).
- Never phrases "I don't know", sensitive replies, credit lines, or audit and memory
  commands.
- English only. The generated wording still has article and agreement mistakes (see the
  Phase 1 follow-up report), which the model can learn.
