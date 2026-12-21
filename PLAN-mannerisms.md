# PLAN: mannerisms (sarcasm, slang, idioms and other non-literal language)

Status: planned. Build in stages, stopping after each one for review. Follow PRINCIPLES.md, DECISIONS.md and PLAN-tools-and-connectors.md (plugins, audit trail, licence gate).

## The idea

People often don't mean exactly what their words say. peesoML gets a set of small specialist modules, one per kind of non-literal language. When something doesn't add up, it consults them before taking words at face value:

> "Oh great, the server's down again."
> The literal reading is happy; the situation is bad. The sarcasm module scores it high, so the answer responds to the real meaning.

If no module is confident, it says it isn't sure, or asks. If it's something new, it learns it.

## Rules

- **No transformers.** Modules use word lists, rules, HDC prototypes and the existing mismatch signal. Small CPU-friendly classifiers are allowed only in their own plugin crates.
- **Understand, never copy.** From any outside text (datasets, news, forums) it keeps patterns, cues and meanings, never the posts themselves. Raw text is thrown away after learning, like the books.
- **About the user: ask about words, never habits.** It may ask what a word or phrase meant ("when you said 'that box is cooked', what did you mean?"). It never interprets the user's behaviour or mood ("you seem stressed on Fridays"). Stated in PRINCIPLES.md.
- **Honest confidence.** Each module returns a reading plus a confidence. Below the threshold it says "not sure" or asks. It never states a guess as fact.
- **Licences.** Every dataset goes through the licence gate and is logged. Reddit needs a proper look at its current terms and permission before any use, and isn't used until then. Urban Dictionary is excluded because of its terms.

## How it fits together

1. **Trigger:** a module check runs when the literal reading conflicts with the situation (the existing CA1-style mismatch signal), when a phrase isn't recognised, or when a cue appears ("yeah right", "oh great", "/s", "lol", repeated punctuation, certain emoji).
2. **Ask the modules:** each one returns its reading and confidence. The router picks the most confident reading if it clearly beats the literal one, with a margin check like the other cleanup steps.
3. **Answer:** respond to the chosen meaning. In the middle of the confidence scale, check lightly instead ("ha, I'm guessing that wasn't actually great?").
4. **Credit:** "why did you read it that way?" shows which module, its cues and its confidence. That's the auditable rule.

## The modules

Each one is a removable plugin with its own overlay file.

- **Sarcasm and irony:** a mismatch score between the words' tone (from an openly licensed sentiment word list, licence checked) and the situation's tone (from the concepts' facts, for example "server down" is bad), plus cue phrases.
- **Idioms:** phrases stored as single concepts with their meaning ("kick the bucket" means die), from Wiktionary's idiom categories (CC BY-SA, credited), with references to their origins where known ("Achilles' heel" comes from the Iliad).
- **Slang:** general slang from Wiktionary's slang tags (CC BY-SA). Personal slang goes in the user's own layer ("cooked" means broken), credited "told by user".
- **Hyperbole and understatement:** "I've told you a million times", "it's a bit chilly" (at −20 °C). It spots numbers or intensity far beyond what's plausible for the situation.
- **Indirect requests and politeness:** "could you check the server?" is a request, not a question about ability. "It's cold in here" can be a hint.
- **Rhetorical questions:** "who even does that?" doesn't need an answer.
- **Metaphor and figures of speech:** maps one structure onto another with HDC analogy ("my inbox is a dumpster fire" means chaotic and overwhelming), helped by the idiom list.
- **Euphemism:** "let go" (fired), "passed away" (died), from Wiktionary tags.
- **Humour (later):** puns and jokes. Hard, and comes last.

Adding a module later is just adding a plugin with the same interface: text in, reading plus confidence plus cues out.

## Learning sources

All of these go through the licence gate, and their licences are confirmed before use:
- **News headline sarcasm set** (Kaggle, CC0): satire versus real headlines.
- **Multi-Sarcasm** (listed as CC BY 4.0): confirm and credit.
- **MUStARD** (TV-show sarcasm with tone of voice): the code is MIT, but the clips may have different terms. Check before use. Useful later with the sound plan for tone of voice.
- **Wiktionary** idioms, slang and euphemisms (CC BY-SA).
- **Later:** Reddit and other forums, only once their terms and permissions are confirmed.

## Asking the user, politely

- **When:** only after the same unknown phrase or pattern comes up a few times, not every time.
- **How often:** batch the questions, at most once a day ("I came across three things I didn't understand"). The user can answer, say "no idea", or say "stop asking about that one".
- **Long answers are welcome.** A long, nuanced explanation is stored as a taught record and digested during dreaming (once it exists), linked to what it already knows. Until then, it's stored and used as written.
- **Two layers of learning:** questions about language in general ("why do people say 'break a leg'?") build general understanding. Questions about the user's own words build the personal layer only.

## Stages

1. **Router and trigger:** the mismatch trigger, the module interface, and the sarcasm module with cue phrases and the mismatch score.
   - Gate: held-out accuracy on a licence-cleared sarcasm set, against two baselines (always literal, and cue words only). The 20 questions mustn't drop.
2. **Idioms, slang and euphemisms** from Wiktionary, plus personal slang through teaching.
   - Gate: precision on a held-out list of idioms in sentences, and personal slang recalled in a new session.
3. **Hyperbole, understatement, indirect requests and rhetorical questions.**
   - Gate: per-module held-out accuracy on a small hand-labelled dev set and a separate test set.
4. **Asking the user:** the batched question queue, "stop asking", and taught explanations.
   - Gate: never more than the daily limit, and nothing about habits ever gets asked. Add a test for this.
5. **Metaphor through HDC analogy, then humour.**

Each stage reports per-module precision, recall and confidence calibration (when it says 80% sure, is it right about 80% of the time?).
