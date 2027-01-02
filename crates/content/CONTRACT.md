# `content` Crate Contract

Content levels, 18+ confirmation, accounts and devices. peesoML is for adults only; this
crate keeps the record of who confirmed that, and what each account and device may hear.

## Inputs
- `data/content/profanity.txt` and `data/content/adult-factual.txt` (one word or phrase per
  line), `data/converse/sensitive.txt` (sensitive topics).
- `data/content/adult-two-sign.txt`: words with an everyday meaning too; each is adult-factual only in a
  text that also has a word of `data/content/adult-signs.txt`.
- `data/content/adult-exempt.txt`: what a text is about that makes it no adult content (abuse, crime,
  law, history, health, attitudes), and what is never exempt (explicit words; with a minor, anything
  not said to be abuse or a crime). `Lists::hits` drops adult-factual hits from such a text. A safety
  list, reviewed by the repo admin.
- `data/content/adult-subjects.txt`: the subjects a source labels a sense with that make its
  definition adult-factual (read when a dictionary is made; see the `dictionary` contract).
- `data/terms/adults-only.txt` and `adults-only-short.txt`: the adults-only clause (owned by
  the terms work); its SHA-256 is the clause version logged with each confirmation.
- The accounts file (`accounts.json`, beside the personal files, never in the repo).

## Outputs
- `Level`: general, profanity, adult-factual, sensitive; `Lists::hits` tags the words and
  phrases of a text (whole words only).
- `Allowance`: profanity and adult-factual, each off unless the account opts in. General and
  sensitive are always allowed (sensitive replies are chat's careful templates).
- `accounts::Store`: first-time setup (the clause must be ticked), accounts (self-confirmed
  18+, or confirmed by an admin for household accounts), devices (shared voice devices stay
  at general whatever the account allows, unless an admin changes that device), and
  `allowance(account, device)`.
- The audit trail `<accounts>.audit.log` (time, action, who, detail): every 18+
  confirmation (with the clause version and who confirmed) and every level change.

- API keys (`keys`): made for one account, shown once, stored as SHA-256 with a short id, the
  account and the time; making and revoking one goes in the audit trail by its id.

## Rules
- No age bands and no accounts for minors. peesoML does not verify ages.
- Adult-factual means frank, factual health, anatomy and relationship information. Erotic,
  flirtatious or roleplay content is never produced, at any setting.
- The lists are safety lists, reviewed by the repo admin. They cover anatomy and sexual health, sex
  aids, pornography and sex work; the signs alone hide nothing.
- Lists are whole-word matches; ambiguous words ("ass", "cock", "bastard", …) are left out on
  purpose, so ordinary facts are not withheld.

## Forbidden Operations
- Writing any HDC image or personal record; network access; storing anything but names,
  settings, times, clause versions and the hashes and ids of API keys; showing a key twice.
