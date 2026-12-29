# PLAN: real conversation (understand, think, want, say)

Status: planned. Build in stages, stopping after each one for review. Follow PRINCIPLES.md and DECISIONS.md (honesty, credit, never fosters dependency, auditable). The anti-cheat rule from PLAN-brain-like-learning.md applies: no hand-picked test cases, seeded dev and held-out draws, and general rules only.

## The idea

People don't talk by predicting the next word, and they don't just look up one fact. They understand what was meant, think about it, have something they *want* to get across, then choose their words for the person in front of them. peesoML should work the same way:

1. **Understand:** turn what was said into a meaning.
2. **Think:** work out the answer in steps, using working memory.
3. **Want:** decide what it's trying to do in this turn (its communicative goals).
4. **Say:** plan the reply, choose the vocabulary, and build sentences with real grammar.

No step guesses the next word from probabilities. The conversational engine (the small network) becomes optional polish on top, and is retired if the grammar sounds good enough.

## Rules

- **Wanting to talk serves the user, never engagement.** peesoML may want to explain, share something relevant, ask a useful question or tell a true story. It never tries to keep the user talking, never fishes for attention, and never measures success by conversation length. (This is the "never fosters dependency" principle applied to conversation.)
- **Every fact said is a fact it has,** with credit. Stories are true: they come from its own episodes and observations, or from credited sources.
- **Every choice can be explained.** "Why did you say that?" shows the goal it was pursuing, the facts used and why each word was chosen.
- **A chattiness dial,** set by the user: brief, normal or chatty. It also reads cues: short replies or "ok" mean it should wrap up.

## Stage 1: understand

- **Meaning frames for what the user says:** intent (ask, tell, remember, correct, chat, command), subject with its sense, relation, constraints (time, place, quantity) and references to earlier turns.
- **Grammar-based parsing:** use Grammatical Framework (GF), so one English grammar both reads input and writes output. Check the licences (runtime LGPL/BSD, application grammars free to license, compiler GPL as a build tool only) and log them. Unknown phrasing falls back to the existing concept matcher, then to "did you mean…?". It never guesses.
- **Follow-up memory (starter hippocampus):** the last few turns' subjects and frames are kept, so "it", "they", "that" and "what about…?" resolve to the right thing.
- **Missed-questions log:** every real question it can't understand or answer is saved (only on the user's own device or server). The dev list grows from these.

## Stage 2: think

- **Working memory:** a small, bounded scratch space holding the question's meaning, partial results and open sub-questions.
- **Stepwise querying:** answer by chaining lookups (what it is → what it's for → what it needs → known causes), stopping when confidence is enough or nothing more helps.
- **Decide the move:** answer, answer and offer more, ask a clarifying question, say "I don't know" (and offer to look it up), or queue it for dreaming ("I'll think about that tonight", only if it's really queued, and it must report back later).

## Stage 3: want (communicative goals)

Each turn, peesoML picks one main goal and at most one extra:

- **Main goals:** inform, explain (why/how), clarify, acknowledge, confirm, correct itself, refuse honestly.
- **Extra goals ("growing the conversation"):**
  - share one relevant fact it thinks the user would find useful, judged by the user's stated interests and current topic.
  - offer a next step ("want me to check the logs?").
  - ask one genuine question when it noticed a gap (the wonder layer's curiosity).
  - tell a short true story from its own episodes ("last month a drive on this server showed the same warning…").
  - report back on something it promised to think about.
- **How it picks:** a drive score per goal from relevance to the question, usefulness to the user's ongoing tasks, curiosity (learning progress, as in the wonder plan), and whether the last offer was taken up. It's scaled by the chattiness dial and the user's cues. If the user ignored or declined the last extra, the next one is less likely.
- **Never:** guilt, flattery to prolong the chat, invented stories, or questions about the user's habits or feelings that they haven't raised. (The mannerisms plan's "ask about words, never habits" rule applies.)

## Stage 4: say (content plan, vocabulary and grammar)

- **Content plan:** order the reply as answer first, then reason, then extra, then source. Join facts with real connectives ("because", "so", "but", "which means").
- **Story structure** when telling one: setting, what happened, what it learned, all from a real episode.
- **Vocabulary choice,** a scored and explainable choice among candidate words for each concept:
  - **The user's own words first,** including their slang from the personal layer.
  - **Register** that matches the user (casual or formal), learned from how they write.
  - **Clarity:** prefer common, everyday words (for example the everyday name over a technical synonym), unless the user is using the technical term.
  - **Consistency:** never vary technical terms within a conversation (the same thing keeps the same name).
  - **Variety:** avoid repeating the same non-technical word or opening in nearby sentences.
  - **Safety:** never use words with derogatory or offensive usage labels (from the fairness check), and respect the account's content levels.
  - Candidates come from WordNet synonym sets and the dictionary, with frequency from an openly licensed word-frequency list (licence checked).
- **Realisation:** GF builds the sentences, with agreement, articles, verb forms and noun phrases handled by the grammar, so errors like wrong articles or bare verbs can't happen.
- **The faithfulness check still runs** on every sentence. The conversational engine may optionally rephrase for variety, under the same check.

### Meta phrases: the feel of a thing

Someone asked about YouTube doesn't say "YouTube can entertain". They know that it does, and it shapes how they talk about it: "It's a video site. People watch all kinds of things on it." Links between concepts are that kind of knowledge: what a thing calls to mind, not something to read out. We call them **meta phrases**. Today they come from ConceptNet; other sources can join it (see "What a source is for").

- **What it is comes from a real definition:** the user's own memory and the fact packs, then a description, then the dictionary. A meta phrase is never the definition. If nothing says what it is, peeso says so and offers to look it up.
- **The meta phrases around a thing are its feel:** what people do with it, where it is found, what goes with it. Together they choose:
  - **the angle:** which of its true facts are worth saying (for YouTube the watching, not the server software);
  - **the verbs:** you watch videos, play a guitar, run a server;
  - **what comes next:** which fact joins on, and which question is worth asking.
- **It may colour the wording, never add a claim.** Anything said as a fact has a source of its own. A link can be said only in a full sentence about what people do ("People use it to watch videos"), when several contributors gave it or a second source agrees. One person's link ("CAD is a villain") only counts as a hint, and is never said.
- **Asides** ("it's easy to lose an afternoon there") come only from a small list written and checked by hand, and only sound like a common saying, never like a fact or peeso's own experience.
- **What people feel about people and groups is left out.** Links about them carry prejudice, so they shape nothing.
- "Why did you say it like that?" shows the meta phrases that shaped it.

*Example.* Definition: a video sharing website. Feel: watching, music, fun, wasting time. Said: "YouTube is a video sharing website. People use it to watch videos and listen to music."

### What a source is for

Each source says what its facts are good for. The engine goes by that role and never by a source's name, so a new source fits in without changing the engine.

| Role | What it gives | Today | Used for |
| :--- | :--- | :--- | :--- |
| **Definition** | what a word or thing is, strictly | Open English WordNet, Wiktionary, the IT pack | "What is X?" |
| **Description** | what one particular thing is, in a line | the start of a Wikipedia page; Wikidata, if its descriptions are brought in | "Who or what is X?" for names |
| **Detail** | facts that flesh out a thing: dates, places, counts, who and where | Wikidata, the fact boxes of Wikipedia, the packs | direct questions, and filling out an answer |
| **Meta phrase** | how concepts hang together: used for, found at, goes with | ConceptNet | wording and angle; "what is it used for?" in a full sentence |
| **Told** | what a person said about their own life | personal memory | that person only, and first |

- **A role belongs to a kind of fact in a source, not to the whole source.** ConceptNet carries some dictionary definitions from WordNet: those are definitions, its links are meta phrases.
- **A role is not trust.** The role says what a fact may be used for. How often it is right is in the historian's table (PLAN-historian.md). Both must allow a fact before it is said.
- **Each source declares its roles** in the same list as its licence and credit (`data/sources.tsv`). A source or a kind of fact without a role isn't used in answers, and the build says so.
- **Adding a source** then takes: its licence checked, its roles declared, its kinds of facts matched to ours, and the gate for each role. A new source of meta phrases joins the ones there are: links that agree count for more, and copies of each other count once.
- "Why did you say that?" can name the role: "that's what it is" or "that's what people link it with".

*Gate:* a made-up second source of meta phrases is added in a test without changing the engine. It shapes the wording, is never given as a definition, is credited, and leaves nothing behind when removed.

### Measuring both

100 fresh things, scored once. Every statement has a source, and no claim comes from a link alone. In a blind comparison, people judge which answer sounds more like a person, and whether each one is true.

## Measuring it (without rewarding chattiness)

- **Correctness:** facts and credit unchanged against the current chat, on the 20 questions and the dev list.
- **Understanding:** the share of held-out user questions parsed into the right frame, including follow-ups. The missed-questions log feeds the dev side only.
- **Usefulness of extras:** how often offered extras are accepted, and how often users say "stop" or wrap up straight after one. Extras that annoy count against the score.
- **Never optimise for conversation length or time spent.**
- **Blind human ratings:** whole short conversations, the new pipeline against the current chat, drawn by script.

## Stages and gates

1. Understand, plus follow-up memory and the missed-questions log.
2. Think: working memory and stepwise queries.
3. Say: content plan, vocabulary choice, meta phrases, and GF realisation (main goals only).
4. Want: extra goals, the chattiness dial, true stories and report-backs.

Each stage reports against the current chat, on held-out sets, and stops for review.
