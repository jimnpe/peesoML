# PLAN: understanding the user with little to no extra compute

Status: planned. Build in the stages below, stopping after each one for review. **This plan replaces the heavier Stage 1 options in PLAN-conversation.md** (no JVM, no database, no extra services). Where the two differ on understanding, this one applies. Follow PRINCIPLES.md, DECISIONS.md and the anti-cheat rule (seeded dev and held-out draws, general rules only).

## The budget (hard limits, checked in CI)

Compared with today's `chat` on the same benchmark (bench/2026-12-19-tiers: 200 dev questions plus the 50-turn chat, 2 cores):

| Measure | Allowed increase |
|---|---|
| Median answer time | ≤ 0.5 ms |
| p95 answer time | ≤ 5 ms |
| Peak memory (RSS) | ≤ 20 MB |
| Startup time | ≤ 0.05 s |
| Extra processes, containers or services | none |

Also run once under a 256 MB memory limit. If any stage breaks the budget, it stops and reports. It isn't merged.

## The core idea: cheapest first, and only when needed

Each layer runs **only if the cheaper one before it failed**, so the common case costs nothing new:

1. **Exact match** (today's path)
2. **Rules and templates** (expanded question patterns)
3. **Follow-up memory** (resolve "it", "they", "that")
4. **Extractors** (dates, times, numbers, units)
5. **Tiny grammar** (for longer, well-formed sentences)
6. **Linear intent classifier** (for messy phrasing)
7. **Semantic lookup** (Numberbatch, for unknown words)
8. **"Did you mean…?"** (when still unsure)

Everything heavy is **precomputed at build time**. Nothing is trained or indexed while answering.

## Before building: what to learn from Rasa and Tock

- **Rasa Open Source** (Apache 2.0, in maintenance mode). Before Stage 1 starts, review its intent, slot and dialogue-policy design and its test formats. Reuse ideas where they fit the budget and the rules, and log in DECISIONS.md what we took, what we didn't, and why. Any code or data taken keeps its notice in THIRD_PARTY_NOTICES.md.
- **Tock** (Apache 2.0). Don't adopt the platform: it needs a JVM and MongoDB, which the budget rules out. The missed-questions review in Stage 1 is modelled on Tock Studio's labelling screen (see a sentence with the detected intent and its confidence, correct it, validate it), as a CLI.

### What the Rasa review found (2026-12-22)

Read at commit 60a3cff of Rasa Open Source: the docs on intents, slots, forms, policies, fallback and testing, and the example bots.

| Rasa's idea | Taken? | How, or why not |
|---|---|---|
| Few intents, with the detail in the slots ("avoid intent confusion") | Yes | Ten question types, each with one or two concepts. A new wording is a new sentence shape, never a new type |
| Rule policy first, learned policies after it, by priority | Yes, the rule half | Fixed order, cheapest first. There are no learned policies |
| Forms: the bot asks, and the next message fills the slot. Anything else is answered as usual | Yes | "What do you mean by it?", "Want me to remember that?" and "Would you like me to research it?" wait for one turn, and stay open after "not sure" |
| `max_history` (5 in its example) | Yes | The last five questions, concepts only |
| Test stories: whole conversations as tests | Yes, in our own format | `tests/stories/`, comparing the actual replies, not action names |
| Out-of-scope messages as a test set | Yes | 1,823 real messages to Rasa's own help bot, which peesoML should say it doesn't know |
| Two-stage fallback: "did you mean…?", then ask to rephrase | Yes, the first half (Stage 3) | It asks once. After a "no" the next message is a new question |
| Real messages over generated ones | Yes | The missed-questions log, and a set written by friends (still needed) |
| DIET classifier, TED policy, response selector | No | Neural networks, and TED is a transformer: PRINCIPLES.md rules them out |
| Slot types, domain files, action server, tracker stores | No | They serve business bots, and need extra services |
| Sessions that expire after an hour, slots carried over | No | A chat session is one process. Only personal memory outlives it |

## Stage 1: free wins (rules, follow-ups, extractors)

Status: built on 2026-12-22 and merged. Results are in DECISIONS.md.

- **More question patterns:** expand the rule-based question types from the missed-questions log, as general patterns (not one per question). Cost: a few string checks.
- **Follow-up memory:** a ring buffer of the last 5 turns' meaning frames (subject, sense, relation). "It", "they", "that", "what about X?" and "and where?" resolve against it. Cost: a few hundred bytes per session.
- **Extractors:** dates, times, durations, numbers and units ("next Tuesday", "in 3 hours", "512 GB") as compiled Rust rules (regex or finite-state). Port the *rules* from Duckling (licence checked and logged); don't run Duckling as a service. Cost: microseconds.
- **Missed-questions log:** every question that ends in "I don't know" or "did you mean…?" is appended to a local file on the user's own server, never sent anywhere. Review it with `peeso-cli missed list|label|ignore`, a command-line version of Tock Studio's labelling screen: tag the intent and key words, and labels feed the dev list and the classifier.

## Stage 2: tiny grammar

Status: built and merged on 2026-12-23. The hand-written Rust grammar was kept (DECISIONS.md).

- Only for sentences the rules don't catch, and only up to a set length.
- Compare two options and pick the one that fits the budget:
  1. A Grammatical Framework (GF) English grammar compiled at build time, run through GF's C runtime (licence: LGPL/BSD runtime; check the Rust binding situation).
  2. A small hand-written Rust grammar for the question shapes peeso actually supports.
- Log the choice and its timings. If GF can't meet the budget, use option 2.

## Stage 3: linear intent classifier

Status: built and merged on 2026-12-23. The repo admin widened the training data to MASSIVE and CLINC150.

- **Not a neural network:** a linear model (logistic regression or naive Bayes) over character n-grams and matched concept IDs. A few hundred KB, scored in microseconds.
- Trained at build time on the dev list plus labelled missed questions only. Never on scraped chat.
- Used only when rules and grammar both fail. Below a confidence margin, it hands over to "did you mean…?" instead of guessing.

## Stage 4: semantic lookup (Numberbatch), lazy and compressed

Status: built and merged on 2026-12-23. Only the precomputed neighbours are kept: chat loads no codes and scans nothing.

- ConceptNet Numberbatch, English only (CC BY-SA 4.0, credited), compressed at build time to **512-bit codes** (about 32 MB on disk), plus an int8 copy for re-ranking only if the budget allows.
- **Memory-mapped and opened lazily:** the file isn't touched until the first unknown word, and the OS page cache, not peeso's own memory, holds what's used.
- **Precomputed neighbours:** each concept's top 20 neighbours are stored at build time, so known words need no search at all.
- **Plain scan first.** Use FlyHash only if it clearly beats a plain scan within the budget.
- **It only proposes candidates.** The graph, sense choice and Antonym edges decide, and answers still come from the graph or memory with credit.

## Gates for each stage

- **Fresh held-out sets:** every gate draws new ones with a new seed, never used before. Sets that were scored once are dev material from then on (repo admin, 2026-12-23).
- **Budget:** the table above, measured the same way as the 2026-12-19 benchmark.
- **Understanding:** on held-out rephrasings (drawn by script, plus a set written by friends), report correct, asked ("did you mean…?") and **confidently wrong**. Confidently wrong must not rise.
- **No regressions:** the 20 questions, the dev list, the paired fairness tests and the anti-cheat suite.

## Deliberately left out (they cost compute)

- The Tock platform (JVM, MongoDB) and any always-running NLU service.
- Neural intent models.
- Full 10,240-bit hypervectors for Numberbatch.
- Turning the conversational engine on by default. It stays optional.
