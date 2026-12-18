# `answer` Crate Contract

Answers questions in the REPL (`peeso-cli chat`) from the base graph's typed relations and the
user's personal memory, and says "I don't know" when nothing passes its thresholds.

## Inputs
- A read-only base-graph image (`conceptnet.hdc`) with `<image>.names` (exact concept names,
  required) and `<image>.source` (dataset credit). Only edges are read; vectors are not touched.
- `data/answer.lang`: reply templates (`template <Relation> => "..."`, `say <name> => "..."`).
- `personal.hdc` and `personal.hdc.lang` (optional; created on the first "remember that ...").
- `data/answer_dev.tsv`: the dev list that sets the fact and recall thresholds.

## Outputs
- One reply per line: a template filled with at most 3 stored facts (strongest edge weight first,
  ties to the better-connected concept), a remembered sentence, a hand-written line, or "I don't know".
- `personal.hdc` (+ `.lang`): remembered sentences as plastic bridges (key vector -> personal
  concept) and their text, written through `snn-kernel`'s personal overlay format.

## Forbidden Operations
- **NEVER write the base image** or any read-only `.hdc` file.
- **NEVER invent a fact or a source.** Every fact is a stored edge; every credit is the image's
  `.source` line, "your personal memory", or "no source".
- **NEVER answer below the thresholds**; they are set on the dev list, never on EVAL_QUESTIONS.md.
- No network access, no neural networks, no LLMs.
- Stays under 512 MB peak resident memory while answering.
