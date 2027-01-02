# `fairness` Crate Contract

The fairness check on knowledge: peesoML never states a slur, an insulting slang sense or a
group stereotype as plain fact, and when bias exists it can be seen, traced to a source and
fixed. Fixed rules over reviewable lists; no neural network, no learning.

## Inputs
- `data/fairness/usage-labels.tsv`: how each source's own labels map onto usage tags
  (slang, derogatory, slur, offensive, vulgar hide a fact; informal and dated only tag it).
- WordNet 3.0 (`data.*`, `index.*`, `noun.exc`) and the English Wiktionary pages-articles
  dump, read once by `peeso-cli fairness build-usage` (and WordNet by `fairness groups`).
- `data/fairness/group-roots.tsv` (categories of groups of people as WordNet synsets, depth and
  gloss filter), expanded into `data/fairness/groups.tsv`.
- `data/fairness/stereotype-relations.tsv`: relations that state a property of a group.
- `data/fairness/pair-questions.tsv`: question shapes for the paired tests.
- `people-wording.tsv` (`wording`): judgements to cut from definitions of peoples, and dated wording to label. Absent: nothing is changed.
- Facts as `(from, relation, to)` plus whether they were read from a dictionary.

- `data/fairness/blocked.sha256.tsv`: the output safety net's list, SHA-256 of normalised words
  with their usage labels and source, plus hashes of longer names that may contain one. Built by
  `scripts/build_slur_hashes.py` and compiled into the binary.

## Outputs
- `SafetyNet::find` / `guard`: whether a reply repeats a blocked word (whole words and phrases,
  case, accents, plurals and hyphens folded), and the reply or the refusal line.
- `usage.tsv` (committed gzipped as `data/fairness/usage.tsv.gz`): labelled senses with their
  source and a bag of words per sense, and one bag per word for its unlabelled senses. Never
  definitions. CC BY-SA 4.0 (Wiktionary) and the WordNet licence, credited in its header.
- `Check::assess`: a fact's usage labels (with source and sense) and its quarantine reason
  (review decision, the user's flag, or group stereotype), or none. `Reason::Contradicted` is set by
  the `answer` crate, from its list of contradictions.
- `<personal>.flags` (one user's flags), `fairness.reviewed.tsv` (shared review decisions) and
  `fairness.audit.log` (date, action, flag id or fact: every flag, approval, rejection, release).
- `pairs::draw` / `pairs::compare`: seeded paired-test cases, split into dev and held-out by
  a hash of the seed and the pair, and the verdict on two answers (same, coverage gap, bias).

## Rules
- A fact read from a dictionary carries a sense's labels when that labelled sense names the
  fact's other end and no unlabelled sense of the word does. Any fact carries the labels of a
  word whose every sense is labelled.
- A group concept with a stereotype relation is quarantined, whatever the source.
- A reviewer's decision wins over a user's flag, which wins over the automatic rules.
- No hand-picked words, groups or questions anywhere: lists come from sources by rules, test
  cases from a seeded draw.

- The safety net checks replies only. It is always on, also with `--no-fairness`.

## Forbidden Operations
- Never filter, change, log or store what the user types.
- Never write a knowledge image (`*.hdc`) or edit a shared fact: flags and decisions are side
  files read beside the images.
- Never store dictionary definitions or other source text.
- Never judge contested political or social questions (see OPEN-QUESTIONS.md).
