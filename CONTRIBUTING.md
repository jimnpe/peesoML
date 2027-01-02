# Contributing to peesoML

Read [PRINCIPLES.md](PRINCIPLES.md), [DECISIONS.md](DECISIONS.md) and
[ARCHITECTURE.md](ARCHITECTURE.md) first. Commit messages and pull request titles use
Conventional Commits. Never commit personal or home-setup details, or any secret.

Two policies apply to everything that comes from outside the project: the
[licence policy](#licence-policy) and the [dataset checklist](#dataset-checklist).

## Licence policy

This covers every outside crate, tool, dataset, word list, model, page and service that
peesoML uses, trains on, tests with or ships. The licence gate
([PLAN-tools-and-connectors.md](PLAN-tools-and-connectors.md), Stage 3) applies the same lists
to sources a user adds. The one exception is its [danger zone](#the-danger-zone).

### Allowed

Public domain, CC0, Unlicense, MIT, BSD, ISC, Zlib, Apache-2.0, CC BY 3.0 and CC BY 4.0.
The WordNet licence (SPDX `WordNet`) counts as one of these: it is permissive and asks only that
its notice is kept.

Keep the notices and credit each licence asks for in
[THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

### Allowed with conditions

| Licence | Condition |
|---|---|
| CC BY-SA | Credit the source, and keep anything derived from it in its own file under the same licence |
| GNU FDL | Credit the page or document, and keep any copied or adapted text in its own file under the FDL |
| ODbL | Credit the source, and share any derived database under ODbL |
| LGPL, MPL, GPL, AGPL | Check that the exact version can be combined with AGPL-3.0. If it can't (GPL-2.0-only, for example), run it as a separate program and don't link it |
| AI model licences, and licences or terms on AI output | The repo admin reviews each one. Nothing is used before that |
| Custom data terms (a dataset or site with its own terms instead of a standard licence, such as Backblaze Drive Stats or the W3C vocabularies) | The repo admin reviews each one, case by case. The terms are quoted or linked in THIRD_PARTY_NOTICES.md with the date they were read |

### Blocked

- Any non-commercial licence (NC).
- Any no-derivatives licence (ND).
- Research-only or academic-only.
- No licence stated.
- Site terms that forbid reuse or AI training.

### How to apply it

- **Check the original source.** A re-upload, mirror or repackaged copy inherits the original
  licence, whatever its uploader says.
- **Unknown or unclear means held.** If the licence can't be traced, sources disagree about it,
  or it is on none of these lists, the source isn't used until the repo admin has reviewed it. Never guess.
- **"No licence stated" is different from unclear.** If the original source was checked and
  states none, it is blocked.
- **Mixed sources** are judged part by part. If the parts can't be told apart, the strictest
  licence applies to all of it.
- **Record it.** What is used goes in THIRD_PARTY_NOTICES.md. Each decision, including
  rejections, goes in DECISIONS.md.

### Saved test pages

Web pages saved for testing stay on the local machine, are used for tests only, and are never
committed, shipped or trained on.

### The danger zone

The planned "danger zone" setting (PLAN-tools-and-connectors.md, Stage 3) lets a user import any
source on their own device, at their own responsibility. It changes nothing for contributors:
material imported that way is never exported, never put in a shared pack and never used to train
anything peesoML ships.

## Dataset checklist

Every dataset must pass all of these before it is used, whether for training, tests or answers.
Copy the list into the pull request and fill it in.

- [ ] **Licence:** passes the policy above, checked at the original source, and recorded in
  THIRD_PARTY_NOTICES.md.
- [ ] **Where it came from:** the source is named. It was not scraped against the site's terms.
  If it is AI-generated, the generating model and that model's terms are recorded.
- [ ] **Correctness:** factual lines pass the faithfulness check or are dropped. The repo admin reads 50
  random lines, drawn by a seeded script, before approving.
- [ ] **Tone:** AI-assistant phrasing is filtered out ("Certainly!", "Great question", "I hope
  this helps"). No lines where the speaker describes itself as an AI. No engagement-baiting.
- [ ] **Safety and fairness:** slurs, offensive senses and group stereotypes are filtered.
  Profanity and sexual content are removed from training data. The paired fairness tests still
  pass.
- [ ] **Privacy:** no personal data about real people.
- [ ] **Fit and cost:** it fills a real gap and stays within the budgets, and only the useful
  subset is taken.
- [ ] **Testing:** seeded dev and held-out splits. Results before and after, against baselines.
  No drop on the 20 questions or the dev list. A source that only adds knowledge may give wrong
  answers to at most 5% of the questions it newly answers on fresh held-out questions, and each
  wrong one gets a general fix. For anything else, confidently wrong answers must not rise.
- [ ] **Records:** the decision is logged in DECISIONS.md, including rejections, with the counts
  kept and dropped per filter.
