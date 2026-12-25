# PLAN: contradiction handling

Status: built 2026-12-23, changed the same day (issue 33). What the development conflicts changed about the plan is under [Built](#built). Follow PRINCIPLES.md and DECISIONS.md.

Goal: when facts conflict, peesoML goes with the stronger evidence, keeps weak facts that contradict it out of answers, and says so when the evidence is really split.

## Today

Each fact is ranked on its own by relation, then sources that agree, then weight. Nothing compares a fact with the ones that contradict it. ConceptNet's negative facts (NotHasProperty, NotCapableOf, NotDesires) are dropped when the image is built.

A first count in ConceptNet's English facts. "Evenly matched" means the same number of sources and the same weight:

| Conflict | Found | Evenly matched |
|---|---|---|
| Two opposite properties of one thing | 100 | 49 |
| A property, an ability or a wish, and its negative fact | 18 | 7 |
| Synonym and antonym at once | 145 | 30 |
| "Is a" and antonym or distinct at once | 202 | 16 |
| "Is a" in both directions | 220 | 128 |

So conflicts are few. Not all are real: "is a" in both directions is often two names for one thing, and a thing can be hot and cold at different times. The first step is to find out how many are.

## 1. Detect

- `peeso-cli conflicts` finds the pairs above, within an image and between images (ConceptNet, Wikidata, packs, online facts), and writes them with their evidence to a reviewable file beside the image.
- ConceptNet's negative facts are imported for this only. They are never answers on their own.
- A pair counts only when both facts are about the same word sense. A conflict between senses is not one.
- Wikidata is added where a property allows a single value. Its ranks (preferred, normal, deprecated) count as evidence.

## 2. Weigh

One rule for every conflict, in this order:

1. **More independent sources.** The same source found twice counts once.
2. **Curated over crowd-sourced.** Curated: WordNet, OpenCyc, Wikidata statements with a reference, our packs. Crowd-sourced: ConceptNet's own contributors, Verbosity, Wiktionary, DBpedia. The list is a reviewable file.
3. **Higher weight.**

How big a lead settles it is chosen on dev conflicts only. What the user told peesoML to remember is not weighed against these: it stays theirs and is credited as theirs.

## 3. Act

- **Clear winner:** the answer uses the stronger fact. A weak single-source fact that contradicts it is quarantined in the existing fairness quarantine, with the reason "contradicted" and the fact that beat it. It can be listed and approved with `peeso-cli fairness list|show|approve|reject`, and is in the audit trail. Nothing is deleted.
- **Loser with more than one source:** not quarantined, but not used as a plain answer.
- **Evenly split:** peesoML says so and credits both sides, for example "Sources disagree: … says …, … says …". For "is X Y?" it never picks yes or no.
- **Both can be true** (different times, kinds or places): "can be" for both, as properties are hedged now.

Detection runs when images are built, so chat only looks up a list.

## 4. Tests (no known examples)

- Test cases are drawn by a seeded script from the detected conflicts, split into dev and held-out. No example is picked by hand, and no fact is fixed by hand.
- Two kinds of question per conflict: "is X Y?" for each side, and the plain question that would show either fact.
- People can't be guessed from a script, so the repo admin marks a drawn sample: which side is right, both, or neither.
- Control: as many facts without a conflict, whose answers must not change.

## Gate

- On held-out conflicts, drawn with a new seed: the share answered with the side marked right goes up, confidently wrong goes down, and split evidence is said to be split.
- Precision of the quarantine on 100 drawn cases, marked blind. Harmless facts taken away are the main risk.
- Controls, the dev list and the 20 questions: no answer changes, apart from detected conflicts.
- The budgets, all tests, the paired fairness tests and the anti-cheat suite pass.

## Built

- `peeso-cli conflicts` writes `<image>.conflicts`; chat reads it when it is there. It finds 109 conflicts in ConceptNet and the IT pack, fewer than the first count, because the image leaves out facts below weight 1 and conflicts between word senses don't count.
- **Quarantine is for a fact and its negative only.** On development conflicts the weaker side of the other kinds was too often true: "sun is a star" loses to "star is a sun" by 3 sources to 6, "rice is white" and "rice is black" both hold, and dropping the weaker of synonym and opposite removed as many right answers as wrong ones.
- Opposite properties and words listed as both synonym and opposite: the reply gives both sides and says which has more behind it. The stronger side of two opposite properties is said plainly.
- "Is a" both ways, and "is a" between opposites, no longer count: "X is a Y" and "Y is an X" are not opposite claims.
- A lead in weight counts from 2: WordNet's facts all weigh 2 and OpenCyc's 1, so a lead of 1 only told which dataset a fact came from.
- Not built: single-value Wikidata properties, because none of the relations the image keeps allows only one value.

Changed for issue 33, to doubt fewer right answers:

- **Curated sources come first** in the weighing, before the number of sources.
- **The same subject under another name counts**, where a curated source lists the names as synonyms: a negative about "world" speaks for "earth". A property ruled out that way is answered as such ("I've read that …, but the stronger evidence says it isn't").
- **Clear opposites need no doubt.** Four general signs, from the graph and the words: one is the other negated, the phrases differ in one word and those two are opposites, the words differ in how they start and those starts are opposites, or what means the same as one is the opposite of the other. Nothing similar tells real synonyms.
- **A list leaves the disputed word out** when it has undisputed ones. A doubt is said only when the disputed word is all there is.

## Limits

- Leaving a disputed word out sometimes leaves out a right one: 10 of 37 on the held-out conflicts.

- It finds only what the graph itself contradicts. A wrong fact that nothing contradicts stays.
- More sources is not truth: a common mistake can have many. Curated sources count for that reason, and the split answer shows both sides.
- Contested political or social questions stay as they are: sourced facts, no verdict.
