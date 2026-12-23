# `understand` Crate Contract

What a line means, by fixed rules: other wordings of the questions peesoML can answer, small talk,
follow-ups, numbers, units, dates and times. Also the two local lists of questions chat couldn't
answer. The `answer` crate calls the rules, `peeso-cli` the lists.

## Inputs
- One line of text, and for dates the moment to count from.
- The last five questions of the session (`History`), kept in memory only.
- `<personal>.missed` and `<personal>.thoughts` (optional; created on the first entry).

## Outputs
- `question::read`: a `Question` (type and one or two concepts), or nothing. `Question::plain` is
  the plain wording the `answer` crate's exact rules know.
- `crisis::read`: whether someone (the user, or someone they write about) may be in danger. Errs
  towards yes. It only recognises; `answer` has the numbers.
- `talk::read`: a small-talk act, only when every word of the line belongs to small talk.
  `talk::yes_no`: whether a line accepts or turns down an offer.
- `History::resolve`: the full question a follow-up stands for, or the word nothing fits.
- `number`, `amount`, `when`: values with their unit, date and exactness. A date that reads
  differently in different countries (3/4/2026) or a time in another zone is not read.
- The two lists, one tab-separated line per question, rewritten whole; an empty one has no file.

## Forbidden Operations
- **NEVER answers.** It has no facts and no sources, and it depends on no other crate.
- **NEVER sends or shares anything**, and no network access. The lists stay next to the personal
  store, and the user can read and delete every line of them.
- No learning, no neural networks, no word lists written for one known question.
- No work before it is needed: no files opened, nothing built or indexed at startup.
- `unsafe` only for `localtime_r` in `calendar`.
