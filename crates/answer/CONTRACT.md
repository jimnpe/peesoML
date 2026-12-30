# `answer` Crate Contract

Answers questions in the REPL (`peeso-cli chat`) from every knowledge source (ConceptNet and
Linked Open Data images, the seed pack) and the user's personal memory: the best answer and
any close ones of the same relation, or "I don't know", crediting each fact's own source. Keeps
what the user tells it as structured records the user can list, search, edit and delete.

## Inputs
- Read-only ConceptNet images (`conceptnet.hdc`) with `<image>.names` (exact concept names,
  required), `<image>.source` (dataset credit) and, when present, `<image>.edgeinfo` +
  `<image>.datasets` (per-edge agreeing sources, dataset and licence, and WordNet sense bits
  of both ends; format `PEEDGEI2`, `PEEDGEI1` without senses is still read). Only edges are read.
- Optional `<image>.senseranks`: WordNet 3.0's sense order per word and sense tag (with the
  WordNet licence notice), for sense ties.
- Optional `<image>.near`: each word's 20 nearest concepts, worked out by `peeso-cli compile-near` from
  ConceptNet Numberbatch (CC BY-SA 4.0). Mapped at the first word without facts; no vectors are read.
- Optional `<image>.conflicts`: facts that contradict each other with the evidence for both, worked out by
  `peeso-cli conflicts`. Loaded whole (a few hundred lines); a broken line is an error.
- Almanacs (optional, `--almanac`, made by `peeso-cli compile-wikidata --wide`): see the `almanac` crate.
- `<personal>.never-say` (optional): names or Wikidata IDs that no record is told about.
- Dictionaries (optional, `--dictionary`, made by `peeso-cli compile-dictionary`): see the `dictionary` crate.
- `<personal>.aliases` (optional): words the user confirmed after "Did you mean …?".
- Read-only Linked Open Data images (`lod_base.hdc`) with their `.lang` labels and `.source`.
- The seed pack `data/common_sense_seed.toml` (cause → effect triples, tokens, explanations).
- `data/answer.lang`: reply templates (`template <Relation> => "..."`, `say <name> => "..."`).
- `personal.hdc` and `personal.hdc.records` (optional; created on the first "remember that
  ..."); an old `personal.hdc.lang` is migrated into records and removed.
- `data/answer_dev.tsv`: the dev list that sets the confidence cut-off, the relative ratio, the
  seed match share and the recall threshold.

## Outputs
- Common ground, what-if and why replies built from stored edges only; why replies label every
  step "read" with its source (the `wonder` crate's cause search).
- One reply per line: a template filled with at most 3 facts (by the question type's relation
  priority, then agreeing sources, then weight), a seed-pack explanation, a remembered
  sentence, a hand-written line, or "I don't know".
- Other wordings, small talk, follow-ups and plain statements (`turn`, with the `understand` crate's
  rules): each step runs only when the cheaper one before it had no answer. A statement is
  remembered only after the user says yes to the offer, which lasts one turn.
- Follow-ups by name (`lean`): "she", "its", "there", "and where?" get the name of what the last questions were
  about, told apart by the almanac (a person or not). Two that fit are asked back. A conversation taken up again
  (`new_conversation`, `retell`) reads its last 5 questions once more and stores nothing.
- What was asked of a record is kept for the next line (`again`), whichever source answered: "what about
  Zorbia?" asks it again in full, also after small talk, a question without an answer and a look-up in between.
  Words for a time ("now", "last year", "in 2010") ask for the same fact then. A count of another year isn't told
  as the answer: the reply says what year the newest one is from, and `wants_newer` lets the caller offer a look-up.
- How the last reply came about (`take_trace`, `explain`), for a report: read as, taken for, facts used and
  passed over with the reason. No personal memory is listed.
- Reactions, casual spelling and lines that ask nothing (`chatty`): short replies that take turns. A short line
  that is no question is asked back instead of "I don't know". What is remembered stays as typed.
- Requests it can't carry out and questions with something missing (`asks`): "I can't do that yet", or which one is
  meant; the next bare name completes the question. A close thing is offered only when it works (remembering).
  Small talk around the part of a line that matters is set aside first.
- "Not that I know of" (`whether`): only as a sentence built from the user's own words, else plain "I don't know".
- Capitals (`capital`) in one wording from any source; "no" to "is X the capital of Y?" only from a record.
- Holidays (`own`), for the user's country (`Answerer::country`); another country is named in the reply.
- Who, when, where and how many, by name (`records`): the best known item of that name that has the fact,
  two when they are about as well known (`choice`: a close spelling of one picks it, and a short reply that fits
  neither is asked once more), after anything the user said about it. For "where", a people, a
  landmark or a region comes before a club, a company or a small town of that name (`records_sense`).
- Roles (`roles`): every source says in `data/sources.tsv` (a pack in its `# roles:` line) what each kind of its
  facts is good for: word definition, definition, description, detail, meta phrase, told (personal memory), or "not
  facts". The engine goes by the role, never by a source's name. An image whose source declares none isn't used.
- What a word means (`define`): quoted from the first dictionary that has it, for "what does X mean?". One meaning,
  the main one; the others only when asked for. Definitions of peoples pass `fairness::wording` first.
- "What is X?" (`what`), in this order: what the user told, facts that say what X is (packs, LOD, seed), a
  description, for a brand or company what the almanac says it is (`company`), the dictionary, and a dictionary's
  facts inside a graph. A meta phrase (a link between concepts) is never the answer; it only shapes which sense is
  told. A sense that may not be the one meant is named as the one known (tier DontKnow). With nothing, the reply
  says so with the name and a next step, never a bare "I don't know"; a line with a blocked word gets the bare one.
- Asked about outright ("used for", "where", "what causes", "what if"), a meta phrase is said when three
  contributors or sources agree on it, and never about people or groups. "Is X a Y?" and "why" keep every fact.
- An abbreviation (a Wiktionary `abbr` or `tech` sense) is said as what it stands for, with the long name's
  own definition when nothing else says what it is. With several, up to four are listed, computing first, and a
  follow-up picks one ("the computing one", "the second one"); "what else" gives the rest. One is never given as
  the only one. With no computing meaning the reply says what is known and that none is (tier DontKnow, so a
  look-up may be offered). A word with an ordinary meaning stays the word unless it is written as the
  abbreviation is. A fact reply about such a name writes it with its capitals ("DNS").
- Something typed with capitals or digits is read as a name: never answered with an ordinary word or a
  ConceptNet fact about one; if only the word is known, the reply says so. Its letters are never cut.
- Sums and the clock (`own`), and two questions in one line, each answered on its own.
- What to look up for a question left unanswered (`research::Answerer::target`): the whole name from the question
  as typed, known or not, never one known word of it; for "the singer of X", X; the question in full with "it" worked
  out first, or "it" when nothing fits (asked about, never searched); never a verb or a leftover word; nothing for
  the user's own things; never where a living person was born. A sum or a long question around a name
  (`only_name`) leaves only the name, and `Target::Which` when no name can be told apart: then nothing is sent. `bare_name` takes the
  next line for a name only when it says and asks nothing (`only_name::sentence`); when in doubt it isn't one.
- "What <kind> does X <verb>?" is about X: X is looked up, never the kind, and "it", "they", "he" or "she" in X's
  place means the last thing talked about (with two that fit, it asks). A name or word a source has is never
  taken for a slip in a question word. After a look-up, only a reply whose facts are all about X is given
  (`Reply::is_about`).
- "What is X known for?": the words before the closing preposition are the question's, not the name's, unless a
  source has the whole as a name.
- A name the records have is no slip in a question word (past the line's first word). A thing written as typed
  comes before one that has it only as another name; then the reply shows both, "Wien (Vienna)".
- "He" and "she" find anyone the records hold a birth or death for, also one that is never told (`Item::known`).
  Nobody is taken for either from a name; with two who fit, it asks.
- "What is X?" says what X is (IsA, with "a" or "an" before a kind of thing) before what it can do; a name written
  in mixed capitals in the records ("YouTube") is written so.
- When nothing says what a thing is, a fact about something else isn't given as the answer: "I don't know what X is.
  All I have is this: …", with tier `DontKnow` and the facts, so a look-up can be offered.
- The user's own "a", "an" or "the" comes back in the answer (`article`); names get the capitals their record, page
  or dictionary writes (`written`). ConceptNet writes everything small, so a name only it knows stays so.
- "Did you mean …?" (`guess`, `similar`): a question the classifier recognised, or the same question about
  a word close in meaning. It is asked only when the plain question has an answer from facts and keeps
  every word that says what was asked, and never about a word some source calls the opposite. Another word is
  offered only when it means the same. The user's yes gives that answer; for another word it
  is also kept as an alias. Small talk the classifier is nearly certain of is answered at once; a likely
  question about peesoML is asked back.
- Both sides of a contradiction (`conflict`): said when the other side's evidence is as good or better. A
  fact ruled out by its negative is quarantined. Negative facts are evidence only, never an answer.
- `Answerer::due`: how much the last answer needs its sources named (`Due`): not at all, a plain fact, needed (read
  online, or said with a doubt), or each one (they disagree; then both sides are credited). Whoever shows the reply
  decides what to do with it. "Source?" names the last answer's source, and "what sources do you use?" lists every
  dataset in use with its licence and links, from `data/sources.tsv`; the README's list must be the same (tested).
- A crisis message (`crisis`, found by `understand::crisis`) is answered before every other step, with
  a number from `data/crisis/lines.tsv` for the known country only. Nothing of that conversation is kept.
  Whoever handles a line before `Answerer::answer` does (a report command, an offer to look something up) asks
  `crisis_in(line)` and `in_crisis()` first and leaves the line to `answer`.
- `personal.hdc.records`: one tab-separated record per line (id, date, source, subject,
  relation, slot, value, sentence); `personal.hdc`: each record's key vector, one node per
  record, rewritten from the records on every change with `storage-mmap`'s writer (personal
  overlay layout; no SNN tiers, 2026-12-19); `personal.hdc.audit.log`: date, action
  and record id of every remember, edit, forget, delete and migration (never the content).

## Forbidden Operations
- **NEVER write the base image** or any read-only `.hdc` file.
- **NEVER invent a fact or a source.** Every fact is a stored edge or seed triple; every credit
  is the source's own metadata (ConceptNet's per-edge dataset and licence, the image's `.source`,
  the seed pack), "your personal memory", or "no source". A missing licence is "unknown".
- **NEVER answer below the cut-offs**; they are set on the dev list, never on EVAL_QUESTIONS.md.
- **NEVER keep a deleted record**: delete and forget remove the record line and its bridge.
- No network access, no neural networks, no LLMs.
- Stays under 512 MB peak resident memory while answering.

## Content levels
- `Answerer::levels` is told what may be said here; unset, nothing is withheld. A dictionary sense, a
  fact or an almanac value that may not be said is passed over for the next one that may. "What is X?"
  falls back to what the almanac says the thing of that name is, and `WITHHELD` is said only when
  nothing is left.
- A person's or place's name, written with its capital, is not read as a listed word (`without_names`).

## Abuse and trafficking

A clear disclosure is answered before anything else: told facts are dropped, nothing is logged or
searched, and the reply gives at most two kinds of help from `data/crisis/lines.tsv` (or the
emergency number and what to ask for) and the emergency number. An unsure one is shown the help
once. The chat stays open; after a clear one each answer ends with one line of help until "start
over". A suicide message is handled as before, its line first.

