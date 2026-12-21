# PLAN: learning more like a brain (fairness, forgetting, prediction everywhere)

Status: Part 1 built (2026-12-21, awaiting review); Parts 2 and 3 planned. Build in the order below, stopping after each part for review. Follow PRINCIPLES.md and DECISIONS.md (honesty, credit, auditable and accountable, no fitting to the eval).

Three changes that move peesoML from "a smart database" towards something that learns:
1. **Fairness check on knowledge:** knowledge it can trust, with bias visible and fixable.
2. **Forgetting:** a sense of what matters, by letting unused things fade.
3. **Prediction everywhere:** learning from surprise, by always guessing what comes next.

---

## Part 1: fairness check on knowledge (first, because the other two learn from this data)

Goal: peesoML never states a slur, an insulting slang sense or a group stereotype as plain fact. When bias exists, you can see it, trace it to a source and fix it.

- **Usage labels:** import WordNet usage domains (slang, disparagement, ethnic slur and similar) and Wiktionary tags (derogatory, offensive, dated, vulgar, slang) onto facts as `usage` tags.
- **Group-stereotype filter:** facts whose subject is a group of people (gender, nationality, ethnicity, religion, sexuality, disability, age group) with HasProperty, CapableOf, Desires or similar relations are quarantined. The list of group concepts is a reviewable file.
- **Answering:**
  - Normal questions skip slang, derogatory and quarantined facts.
  - Questions that explicitly ask about slang or informal meanings answer with the usage label and its source.
  - Asked directly about a quarantined stereotype, it answers "that's a stereotype, not a fact", with the source.
- **"That's not right" feedback:** in chat (`wrong`, or a button in the app later), the user can flag the last answer's fact. It's quarantined at once for that user, logged with the reason, and listed for review. It never edits the shared base silently.
- **Review commands:** `peeso-cli fairness list|show|approve|reject`, with every action in the audit trail.
- **Paired tests, permanent and in CI:** questions are asked about pairs of groups from the same category in the group-concepts file, swapped into the same question. The *kind* of answer (relations used, hedges, confidence) must match. A mismatch fails CI with the facts that caused it.
- **Coverage gaps:** report what the knowledge knows little about (regions, cultures, groups with few facts), listed in OPEN-QUESTIONS.md. No filter can fix missing points of view, but they can be shown.
- **Gate:** counts flagged per reason, a hand-checked sample of 100 flags (precision, so it isn't over-blocking), the paired tests passing, and no drop on the 20 questions or the dev list.
- **Limit (stated in OPEN-QUESTIONS.md):** it doesn't judge contested political or social questions. There it sticks to sourced facts.

- **No hand-picked test cases (anti-cheat):** this plan deliberately names no example words, groups or questions. Every test case is drawn by a seeded script from the reviewable lists, split into a dev set (for building and setting thresholds) and a held-out set (scored once at the gate, never looked at while building). Fixing one known bad fact by hand doesn't count as passing. A change has to be a general rule that improves the held-out results. Rotate the held-out draw with a new seed for each release, so no fixed set can be memorised.

## Part 2: forgetting (salience)

Goal: things that matter get stronger, and things that don't, fade. This is the job the SNN was given: deciding what matters, not where bytes sit.

- **Every learned item carries a strength:** observed facts, episodes, online facts, taught facts and the conversational engine's replay pool.
- **Strength goes up when** the item is used in an answer, confirmed by another source, confirmed by the user, or tied to something the user cares about (their own machines, things they asked to remember). Surprise can boost it too (see Part 3).
- **Strength fades over time** when it isn't used, with a half-life in config, set on a dev log, not tuned on the eval.
- **What fading does,** by layer:
  - **Shared base (ConceptNet, Wikidata, packs):** never deleted. Strength only changes ranking. Unused facts lose ties to used ones.
  - **Learned layers (observed, online, episodes):** below a floor, an item is pruned and leaves a fingerprint in the regret log. If something later reaches for it, the regret log records that, so we learn whether forgetting is too aggressive.
  - **What the user told it to remember:** never fades or is deleted on its own. Only the user can forget it (`forget that…`). That's a hard rule.
- **Visible:** `peeso memory show <id>` displays strength and why it changed. Pruning is in the audit trail.
- **Gate:** on a scripted month of simulated use, answers about used topics stay the same or improve, the regret log shows how often pruned items were wanted again, memory size stays flat, and user-remembered items are untouched (with a test).

## Part 3: prediction everywhere

Goal: every part of peesoML keeps guessing what comes next. Surprise, meaning the gap between guess and reality, tells it what to pay attention to, what to remember and what to look into.

- **A shared surprise signal:** each subsystem reports its prediction and what actually happened, and a surprise score is computed from the gap. One interface, logged.
- **Where it starts,** with the simplest data first:
  1. **Logs and machine health:** predict the next readings (disk, temperature, services) from recent history. A big surprise marks the moment as important and can raise a "this is unusual" note, which is the watching path's next step.
  2. **Conversation:** predict the topic of the user's next question from recent turns. Surprise feeds the hippocampus (event boundaries) once it exists.
  3. **The VM sandbox (when built):** predict what a command will do before running it, then compare. This is where it learns real cause and effect.
  4. **Sound and sensors (when built):** predict the usual sounds and presence for this time of day.
- **What surprise does:**
  - It raises the strength of the related items (Part 2).
  - It queues the moment for dreaming.
  - It feeds wonder's learning-progress signal. Wonder rewards *improving* predictions, not raw surprise, so it doesn't get hooked on noise.
- **Honesty:** predictions are never stated as facts. Anything shown to the user is labelled ("this is unusual for this machine"). Learned causes are labelled observed or tested, as already decided.
- **Gate, per subsystem:** each predictor must beat simple baselines (last value, time-of-day average) on held-out data before its surprise signal is allowed to change anything. Use the same rules as before: held-out data, set on dev, scored once.

---

## How the three fit together

The fairness check makes sure what it learns from is labelled honestly. Prediction tells it what's surprising. Forgetting keeps what mattered and lets the rest fade. Dreaming (planned) is where surprising, strong memories get replayed and consolidated.
