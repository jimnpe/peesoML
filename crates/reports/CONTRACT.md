# `reports` Crate Contract

Reports of bad replies, made only when the person types "report this": what a report holds, how it
is written, what is taken out of it, and how long it stays.

## Inputs
- What the caller puts in a `Report`: the messages, the note, the version, the settings, and how the reported
  reply came about. Which messages those are, and whether a crisis keeps them out, is the caller's decision.
- The folder of one account (`<users>/<account>/reports/`), and how many days a report is kept.

## Outputs
- One Markdown file per report, `<date>-<id>.md`, with a list of fixed fields first (`- Report: 7f3a`), so a
  program can read it too. `- Format: 1` counts up when a field changes its meaning.
- `Store`: save, list, read, delete, delete what is too old, and find the reports that still hold a fact.
- `redact`: what looks like a password, an API key, a private key or a card number becomes
  `[removed: looks like a …]`, everywhere in the report. It knows shapes and wordings, not meanings, so it can
  miss things.
- `<personal>.audit.log`: `report-made` and `report-deleted` with the id, never the content (written by the caller).

## Rules
- Only the owner of the folder may read it: folders are made with mode 700, files with 600.
- A message can't pass for a field or a heading: each stands on one line of its own, after a `>`.

## Forbidden Operations
- Saving anything nobody asked for; network access; reading another account's folder.
