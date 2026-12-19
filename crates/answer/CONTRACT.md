# `answer` Crate Contract

Answers questions in the REPL (`peeso-cli chat`) from every knowledge source (ConceptNet and
Linked Open Data images, the seed pack) and the user's personal memory, in confidence tiers
(plain, hedged, "I don't know"), crediting each fact's own source.

## Inputs
- Read-only ConceptNet images (`conceptnet.hdc`) with `<image>.names` (exact concept names,
  required), `<image>.source` (dataset credit) and, when present, `<image>.edgeinfo` +
  `<image>.datasets` (per-edge agreeing sources, dataset and licence). Only edges are read.
- Read-only Linked Open Data images (`lod_base.hdc`) with their `.lang` labels and `.source`.
- The seed pack `data/common_sense_seed.toml` (cause → effect triples, tokens, explanations).
- `data/answer.lang`: reply templates (`template <Relation> => "..."`, `say <name> => "..."`).
- `personal.hdc` and `personal.hdc.lang` (optional; created on the first "remember that ...").
- `data/answer_dev.tsv`: the dev list that sets the plain/hedge cut-offs, the seed match share
  and the recall threshold.

## Outputs
- One reply per line: a template filled with at most 3 facts (by the question type's relation
  priority, then agreeing sources, then weight), a seed-pack explanation, a remembered
  sentence, a hand-written line, or "I don't know"; middling facts get "I think".
- `personal.hdc` (+ `.lang`): remembered sentences as plastic bridges (key vector -> personal
  concept) and their text, written through `snn-kernel`'s personal overlay format.

## Forbidden Operations
- **NEVER write the base image** or any read-only `.hdc` file.
- **NEVER invent a fact or a source.** Every fact is a stored edge or seed triple; every credit
  is the source's own metadata (ConceptNet's per-edge dataset and licence, the image's `.source`,
  the seed pack), "your personal memory", or "no source". A missing licence is "unknown".
- **NEVER answer below the cut-offs**; they are set on the dev list, never on EVAL_QUESTIONS.md.
- No network access, no neural networks, no LLMs.
- Stays under 512 MB peak resident memory while answering.
