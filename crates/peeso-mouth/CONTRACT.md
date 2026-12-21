# `peeso-mouth` Crate Contract

The mouth: a small CPU recurrent network that turns a meaning frame (what the HDC memory has
already decided) into a natural sentence. It is not a thinker. The HDC memory picks the facts,
the confidence, the credit and whether to answer at all. Built in gated phases; Phase 1 is the
meaning frame and the training data. Off by default until it passes its gate.

## Inputs
- The meaning frame (`frame::Frame`), its only input at run time: reply type, question type,
  subject with its chosen sense, relation and direction, ranked objects (with the in-between
  concept for two-step facts), yes/no, confidence tier (plain, probably, unsure), IsA parent
  for inherited answers, credit, credit labels, the user's own words to reuse, options for a
  clarifying question.
- For building training pairs (`mouth-data`), the decided phrasing sources only:
  - the base graph through the `answer` crate (the same replies chat would give) and
    `data/mouth/phrasing.lang` (several variants per relation, tier and question type);
  - ConceptNet 5.7 surface text (from the assertions dump; exact concept spans, weight ≥ 1.0);
  - Simple English Wikipedia lead sentences (the official dump, through `bzcat`), read with
    `online::lead`, kept only when the extracted fact covers the whole sentence;
  - OpenAssistant oasst1 (Apache-2.0) replies to purely social turns, filtered;
  - `data/mouth/handwritten.tsv`.
- `data/mouth/sensitive.txt` (topics never phrased, never trained on) and
  `data/mouth/slang.tsv` (user words for concepts, to teach saying them back).

## Outputs
- `train.jsonl` and `heldout.jsonl`: one `Pair` per line (source, licence, attribution, frame,
  sentence, chat's template sentence where there is one); `report.md` with counts per source.
  Held-out subjects (1 in 10 of those named by at most 30 pairs) never appear in training.
  Kept outside the repository: they hold CC BY-SA text.
- Credit labels are never written by the mouth: sentences carry `{credit1}`, `{credit2}` …
  markers where the system puts the frame's own label text.

## Forbidden Operations
- **NEVER train on book text**, or on anything but the sources listed above.
- **NEVER add a fact, drop a hedge or write a source** (enforced by the faithfulness check, Phase 3).
- **NEVER learn from live chats.** Shipped weights are read-only; later learning comes only
  from replays that dreaming selects, into a separate removable layer.
- No transformers. No GPU. No HDC crate may depend on this crate.
- Never phrases "I don't know", careful replies on sensitive topics, credit lines
  ("where did you learn that?"), or audit and memory commands.
