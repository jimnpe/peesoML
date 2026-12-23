# `peeso-converse` Crate Contract

The conversational engine: a small CPU recurrent network that turns a meaning frame (what the HDC memory has
already decided) into a natural sentence. It is not a thinker. The HDC memory picks the facts,
the confidence, the credit and whether to answer at all. Built in gated phases: Phase 1 the
meaning frame and the training data, Phase 2 the network (`nn`, candle, CPU only), Phase 3
the routing, required words and faithfulness check (`route`, `required`, `check`, `speak`). Off by
default until it passes its gate. See MODEL_CARD.md.

## Inputs
- The meaning frame (`frame::Frame`), its only input at run time: reply type, question type,
  subject with its chosen sense, relation and direction, ranked objects (with the in-between
  concept for two-step facts), yes/no, confidence tier (plain, probably, unsure), IsA parent
  for inherited answers, credit, credit labels, the user's own words to reuse, options for a
  clarifying question.
- For building training pairs (`converse-data`), the decided phrasing sources only:
  - the base graph through the `answer` crate (the same replies chat would give) and
    `data/converse/phrasing.lang` (several variants per relation, tier and question type);
  - ConceptNet 5.7 surface text (from the assertions dump; exact concept spans, weight ≥ 1.0;
    the formula patterns in `data/converse/formulas.txt` dropped);
  - Simple English Wikipedia lead sentences (the official dump, through `bzcat`), read with
    `online::lead`, kept only when the extracted fact covers the whole sentence;
  - OpenAssistant oasst1 (Apache-2.0) replies to purely social turns, filtered;
  - `data/converse/handwritten.tsv`.
- WordNet 3.0 (`--wordnet`) and the ConceptNet article table, for articles, mass nouns,
  plurals and names in the generated wording (`grammar`).
- `data/converse/sensitive.txt` (topics never phrased, never trained on) and
  `data/converse/slang.tsv` (user words for concepts, to teach saying them back).

## Outputs
- `train.jsonl`, `heldout.jsonl` and `heldout_combos.jsonl`: one `Pair` per line (source,
  licence, attribution, frame, sentence, chat's template sentence where there is one);
  `report.md` with counts per source, `mix.md` with one epoch's make-up, `before_after.md`.
  Held-out subjects (1 in 10 of those named by at most 30 pairs) never appear in training;
  held-out combinations (1 in 10 facts of subjects with 20+ pairs) are never linked in
  training. Kept outside the repository: they hold CC BY-SA text.
- A model directory (`converse-train`): `model.safetensors`, `config.json`, `vocab.json`,
  `train.log`. Loaded read-only (memory-mapped); `nn::decode` gives up to `beam` candidate
  sentences, deterministic unless a temperature is set. The directory also holds the
  data's `names.tsv` (`names::NameTable`: written forms and proper/mass kinds of names),
  copied there by `converse-train`; the same table annotates frames at data and run time.
  Beside it go `countability.tsv` (Wiktionary's uncounted words: mass, plural only,
  adjective, verb; `countability`) and `spans.tsv` (the fact spans the check accepts per kind
  of frame, from `converse-spans`; `spans`). Chat will not turn the engine on without
  `spans.tsv`.
- Budgets: model file under 100 MB, under 50 ms per sentence on 2 cores, under 150 MB extra
  memory (`converse-bench`).
- Credit labels are never written by the conversational engine: sentences carry `{credit1}`, `{credit2}` …
  markers where the system puts the frame's own label text.

- `speak::Speaker::say(frame, template)`: the sentence to show (with `{creditN}` markers;
  `speak::with_credit` puts the labels in), which path made it (greedy, beam, template,
  deadline, bypass) within `budget_ms` (chat: 50 ms; beam only when the time left is at
  least `BEAM_COST` times what greedy took), every rejected candidate with its reasons, and grammar flags. Only frames routed
  to the conversational engine are decoded; every sentence the conversational engine shows has passed the check.
- `data/converse/required.txt` and `data/converse/allowed.txt`: the required hedge/modal/negation
  words and the reviewed extra phrasing words (reviewable).

## Forbidden Operations
- **NEVER train on book text**, or on anything but the sources listed above.
- **NEVER add a fact, drop a hedge or write a source** (enforced by the faithfulness check, Phase 3).
- **NEVER learn from live chats.** Shipped weights are read-only; later learning comes only
  from replays that dreaming selects, into a separate removable layer.
- No transformers. No GPU. No HDC crate may depend on this crate.
- Never phrases "I don't know", careful replies on sensitive topics, credit lines
  ("where did you learn that?"), audit replies, memory commands or social replies
  (`route::route`, tested for each).
- Never shows a sentence that failed the check.
- Never says a profanity or adult-factual word unless the frame has it and the account (and
  device) allows it (`check::Checker::content`); never trained on such words (`converse-data`
  drops those pairs with the sensitive ones).
