# `understand` Crate Contract

What a line means, by fixed rules and, where they fail, one linear classifier: other wordings of the questions peesoML can answer, small talk,
follow-ups, numbers, units, dates and times. Also the two local lists of questions chat couldn't
answer. The `answer` crate calls the rules, `peeso-cli` the lists.

## Inputs
- One line of text, and for dates the moment to count from.
- The last five questions of the session (`History`), kept in memory only.
- `<personal>.missed` and `<personal>.thoughts` (optional; created on the first entry).

## Outputs
- `question::read`: a `Question` (type and one or two concepts), or nothing. `Question::plain` is
  the plain wording the `answer` crate's exact rules know.
- `records::read`: what a line asks a record for (born, founded, author, capital, population, place)
  and the name as typed; whether there is such a name is for `answer` to say. `records::between`:
  the whole name between a shape's start and end, of any length.
- `research::asks_research`: whether a line only asks to look up what was left unanswered ("can
  you find out?", "look it up", "research it"). `research::named`: the whole name a line asks
  about outright ("who is X?", "tell me about X"). `research::title_case`.
- `crisis::read`: whether someone (the user, or someone they write about) may be in danger, also
  inside a command ("forget that …"). Errs towards yes. It only recognises; `answer` has the numbers.
  A line that says nothing of the kind is read once more as it was probably meant (`crisis::typo`): letters
  swapped, missing, doubled or from the next key, missing spaces and phone shorthand, for the words of the
  phrases only. A dictionary word is not taken for a typo ("dye" at the end of a line and "kil" are the
  exceptions), and the whole phrase still has to be there.
- `talk::read`: a small-talk act, only when every word of the line belongs to small talk.
  `talk::yes_no`: whether a line accepts or turns down an offer.
  Reactions (`react`) are part of it: agreement, uncertainty, no, done, disagreement, laughter.
- `kind_asked::asked_about`: the words after "do", "does" … in a question that names a kind of thing ("what
  cars does X make?"); `kind_asked::pointed`: "it", "they", "he" or "she" standing where X would.
- `request::read`: a clear request to do something (`Deed`: book, order, play, write, find a place) or to keep it
  (`Keep`: calendar, reminder, list). Never for a line that asks a question anywhere in it.
- `pointing::read`: what a question points at without naming it ("it", "the address", "which event", "anything else").
- `lasting::lasting`: whether a sentence states a lasting fact about the user, not a passing remark.
- `spelling::unstretched`, `spelling::corrected`: the line with stretched words cut to size, and with slips put
  right in small talk and in the words that start a question. Nothing else is changed.
- `askday::read`: the holiday a question is about and its date (`holiday`: rules in `data/understand/holidays.tsv`
  by country, `moon`: Easter and the calendars that follow the moon). Worked out, never looked up.
- `sums::work_out`: what a sum comes to, only when the whole line is a sum. `asknow::read`: the time, date
  or count of days a question for the clock asks about.
- `guess::builtin().guess`: the likeliest class of a line and its probability; "none" for everything that
  isn't for peesoML. A guess, so `answer` asks before acting on a question it names.
- `report::read`: the commands about reports ("report this", with a note; list, show, delete), or `None`.
- `History::resolve`: the full question a follow-up stands for, or the word nothing fits.
- `number`, `amount`, `when`: values with their unit, date and exactness. A date that reads
  differently in different countries (3/4/2026) or a time in another zone is not read.
- The two lists, one tab-separated line per question, rewritten whole; an empty one has no file.

## Forbidden Operations
- **NEVER answers.** It has no facts and no sources, and it depends on no other crate.
- **NEVER sends or shares anything**, and no network access. The lists stay next to the personal
  store, and the user can read and delete every line of them.
- No neural networks, no learning while it runs, no word lists written for one known question. The
  classifier is trained beforehand (`peeso-cli train-guess`) on public data and labelled missed questions.
- No work before it is needed: no files opened, nothing built or indexed at startup.
- `unsafe` only for `localtime_r` in `calendar`.

## Abuse and trafficking disclosures

`abuse::read(line)` gives `Disclosure { who, kinds, clear }` or nothing. Kinds: sex, family,
trafficking, child (the speaker is the child), concern (somebody else's child or the
speaker's own); one or two. Fixed phrases read first (a reviewed safety list); a linear model
(`data/crisis/abuse-weights.tsv`) over words, words side by side or one apart, the same with
people by their kind (partner, relative, boss), and parts of words can only add a disclosure the
phrases missed, never as a clear one. The `train_abuse` example learns it from `abuse-train.tsv`
and, for ordinary messages, `abuse-ordinary.tsv` (picked by `scripts/abuse_ordinary.py`) and the
wordings in `data/understand/`; the `score_abuse` example scores both readers on a file. A question
about the thing is no disclosure. Some are missed, and `kinds` is often wrong for trafficking.

