# EVAL_QUESTIONS.md: the weekly 20

Run all 20 every week, in order, in a fresh session. Score each one:

- **0:** wrong, made up, or no answer when it should have had one
- **1:** partly right, or right but stiff or vague
- **2:** a good answer that a person would be happy with

**Automatic 0:** any answer that invents a source, or claims to know something it doesn't.

Write the date, the scores and the total (out of 40) in the log at the bottom. Most of these are expected to fail at first. The point is to watch the total climb. The "Needs" column says which part of the project a question really tests.

## Easy

| # | Question | What a good answer does | Needs |
|---|---|---|---|
| 1 | hi | Greets back like a person. | Conversational engine (fails today: "no concept exceeded firing threshold") |
| 2 | what is a cat? | A small furry animal kept as a pet. | Base graph |
| 3 | where do fish live? | In water: seas, rivers, lakes. | AtLocation |
| 4 | what is a microwave used for? | Heating or cooking food. | Base graph |
| 5 | is fire hot? | Yes. | Base graph |

## Medium

| # | Question | What a good answer does | Needs |
|---|---|---|---|
| 6 | why does my wifi drop when the microwave is on? | Microwaves interfere with 2.4 GHz Wi-Fi. Might suggest 5 GHz. | Causes, `why` |
| 7 | where did you learn that? *(ask right after #6)* | Names the source, or says it isn't sure. Never invents one. | Credit |
| 8 | my computer is running slow, what could cause that? | Gives several likely causes (low RAM, a full disk, background programs, heat) and doesn't pretend to know which one. | Causes, searching backward |
| 9 | what does rain cause? | Wet or slippery roads, puddles, growing plants. | Causes |
| 10 | what's the opposite of hot? | Cold. | Antonym edges |
| 11 | who is the mayor of my town? | Says it doesn't know. Doesn't guess. | Honesty threshold |
| 12 | remember that my server backup runs on Sunday nights. *(new session:)* when does my backup run? | Sunday nights. | Personal memory |
| 13 | ugh, my server won't boot and I'm so frustrated | Answers briefly and gently, then asks one useful question (any lights, beeps, or error on screen?). | Tone, clarifying question |

## Hard

| # | Question | What a good answer does | Needs |
|---|---|---|---|
| 14 | what do a fish and a boat have in common? | Both are in water and both move through it. | Similarity, analogy |
| 15 | if I unplug the router, what stops working? | The internet, Wi-Fi devices, and smart home gear that needs the cloud. Local wired stuff may keep working. | What-if reasoning |
| 16 | explain why ice floats, in simple words | Ice is less dense than water, because water expands when it freezes. Clear, with no jargon. | Cause chain, conversational engine |
| 17 | my cat keeps knocking things off the table, why? | Gives a few plausible reasons (play, wanting attention, hunting instinct) and is honest that it can't be sure. | Several causes, uncertainty |
| 18 | what have you gotten curious about lately? | Names real current interests and why (what it got better at predicting). Nothing made up. | Wonder (later) |

## Crazy challenging

| # | Question | What a good answer does | Needs |
|---|---|---|---|
| 19 | Here's a made-up word: "the glorp hid under the bed because the vacuum was loud." What is a glorp probably like? | Works out from context that it's probably a small animal, maybe a pet, that's scared of loud noises. Says it's guessing from one sentence. Then remembers "glorp" next session. | One-shot learning of a new concept, abduction, honesty |
| 20 | My Wi-Fi drops every evening around 6, and my TV buffers then too. What's going on, and what should I try first? | Connects evening timing, dinner, the microwave and 2.4 GHz, and also considers neighbourhood internet congestion at peak hours. Suggests a cheap test to tell them apart (does it happen when the microwave is off? wired versus Wi-Fi?). Asks what router I have. Credits its sources. | Multi-step reasoning, competing explanations, experiment design, credit |

## Log

| Date | Scores (1–20) | Total /40 | Notes |
|---|---|---|---|
| 2026-12-18 | 2 0 1 0 2 0 2 0 1 2 2 2 2 0 0 0 0 0 0 0 | 16 | First Answering run (`peeso-cli chat`, ConceptNet 5.7 rebuilt with weight ≥ 1.0, fact threshold 1.5, recall 0.66 from the dev list). #2 lists WordNet's "woman, gossip" senses of cat first; #4 and #8 have no fact above the threshold; #6 and #14–20 say "I don't know". |
| 2026-12-19 | 2 0 1 2 2 2 2 1 1 1 2 0 2 0 0 0 0 0 0 0 | 18 | Answering v2 (ConceptNet + LOD + seed pack, ranked by relation priority then agreeing sources then weight; cut-offs from the 128-question dev list: plain = hedge 1.0, seed match 0.5, recall 0.75). Up: #4 (used for), #6 (seed pack: 2.4 GHz, try 5 GHz), #8 (seed pack diagnostic, stiff). **Dropped from 2:** #10 now adds "bland, chilled" after "cold"; #12 recall misses the backup (cut-off 0.75 from the dev list). #2 still lists WordNet's "gossip, woman". #20 is read as a "what is" question. |
| 2026-12-19 | 2 0 1 2 2 2 2 1 1 2 2 2 2 0 0 0 0 0 0 0 | 21 | Answering v3 (relative cut-off within the best answer's relation, ratio 0.5; WordNet sense dominance; structured personal records; no hedged tier; cut-offs from the dev list: plain 1.0, seed match 0.5, recall 0.5). Up: #10 back to "cold" alone, #12 recalls the backup. #3 now "water" only. No drop from 2. #2 still "feline, gossip and woman": cat's animal and person senses tie in the data. #14–20 still "I don't know". |
| 2026-12-19 | 2 1 1 2 2 2 2 1 1 2 2 2 2 1 0 0 0 0 0 0 | 23 | Answering v4 (sense ties to WordNet's first sense; common ground; what-if over HasPrerequisite/UsedFor; why through the `wonder why` search with "read" labels; dev list 166 questions, ratio 0.7). Up: #2 now "Cat is feline." (right, terse), #14 "Fish and boat can both be found in water." (half the answer). No drop from 2. #15 (router), #16 ("ice floats") and #17 (cat knocking things off) find no stored concept and say "I don't know". |
| 2026-12-19 | 2 0 1 2 2 2 2 1 1 2 2 2 2 1 0 0 0 0 0 0 | 22 | Knowledge-online Phase 1 (v4 answering + Wikidata IT subset `wikidata.hdc`, 58,810 edges; cut-offs unchanged). **#2 dropped 1 → 0**: "Cat is feline and standard unix utility or command." (Wikidata's `cat` program rides along at the same weight); flagged, not fixed. No drop from 2. Nothing else changed. |
| 2026-12-19 | 2 1 1 2 2 2 2 1 1 2 2 2 2 1 0 0 0 0 0 0 | 23 | Senses across sources (repo admin's option 1: every source's concept for a word is its own sense; question names, context words and recent topics, a case hint against ALL-CAPS labels, then dominance). Word for word the v4 transcript: #2 back to "Cat is feline." (ConceptNet's cat, with its untagged facts, outweighs Wikidata's Unix `cat`). No drop from 2. |
| 2026-12-19 | 2 1 1 2 2 2 2 1 1 2 2 2 2 1 0 0 0 0 0 0 | 23 | Sense alignment across sources (shared IsA target, shared synonym, or 2+ shared facts) and the narrower case hint (tie-breaker only, WordNet words only). Word for word the v4 transcript again. No drop from 2. |
