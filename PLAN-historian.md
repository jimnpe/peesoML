# PLAN: the historian

Status: planned, not built. The code name is **historian** (crate `historian`, switch `PEESO_HISTORIAN=on|off`).

## Why

Peeso treats most facts as true for ever, and trusts a whole source or none of it. That has been patched one case at a time: founding dates, former capitals, old birth dates, countries that no longer exist. All of them come from two missing ideas:

1. **Time.** A fact is true during a period: a capital, a country and an office holder all begin and end.
2. **Trust per kind of fact.** One source can be right about locations and wrong about founders.

The historian gives every fact both, keeps a log of what replaced what, notices gaps, and goes looking for what is missing.

## What it keeps for each fact

| Field | Example |
| :--- | :--- |
| Subject, kind, value | Zorbia, capital, Wugton |
| Begins, ends | 1824; 1901. Each with its precision, or "unknown", or "still going" |
| What the date means | "incorporated", "dissolved" |
| Replaced by, replaces | links to other facts or things; there can be several |
| Source | page address or statement, and its credit |
| Learned on, last checked | when peeso read it and last confirmed it |
| Event or state | decides whether it is checked live |
| Check again after | from the user's schedule |

Rules:

- **"Unknown" is not "still going".** A missing end date never means that something is current.
- **When it was true and when peeso learned it are two different things.** Both are kept.
- **Nothing is overwritten.** A changed fact gets an end and a link to what replaced it. A wrong fact is marked wrong, with the reason. The history can be read and undone.
- Sources that disagree are both kept and both shown, with their credits.

## How it answers

- "What is the capital of X?" gives the current one. "What was it in 1850?" gives the one true then.
- **For something that has ended:** say that it ended, when, and what came after it, then offer to go on with one of those. A successor's facts are never given as the old thing's facts.
- "What came after it" and "where its land is today" are different questions. Say which one is answered.
- Something is called former only when a source gives its end. That is never said of a place that exists or whose status is disputed.

## Fixed and changeable facts

Told apart by the shape of the fact, not by a list of topics, so new kinds of facts sort themselves:

- **An event is fixed.** It happened and is over: a birth, a founding, a release, the end of a country.
- **A state with no end is changeable.** It is true now and may stop being true: who holds a role, where something is based, a population, whether a band is still together.
- **A state that has ended is fixed.** "She was the head from 2014 to 2021" is history.
- Each kind of fact declares whether it is an event or a state. One that doesn't is treated as changeable, the careful choice.

What that means for an answer:

| | With internet | Without, or the site doesn't answer |
| :--- | :--- | :--- |
| Changeable | **Checked live first**, then answered and stored | The stored fact, with its date: "As of 3 March 2030, …" |
| Fixed | From memory | From memory |

- A live check reads one page and has a time limit (3 seconds, a setting). After that the stored fact is given with its date, and the check finishes in the background. If it finds something else, the person is told at their next message.
- The same fact asked again within 10 minutes (a setting) isn't fetched again. Sites' own limits always come first.
- It follows the search setting: `off` never goes online, `ask` asks before the first live check in a chat, `always` just checks.
- A live check sends the public name of the thing each time. The settings page says so.
- The answering budget below is for answers from memory. Live checks are measured separately.

**When a live check disagrees with memory:** give the new answer with its source, and say that it changed. The old fact is filed as history only once a second, independent source agrees. Until then both are kept, the new one marked "one source so far".

**Fixed facts are looked at again too,** because records get corrected. The user picks how often: weekly, monthly, yearly or never (default monthly). Only facts that peeso has read online or told someone are looked at again, never the whole almanac, spread out over the period and within the daily limits. If the list doesn't fit the schedule, the control panel says so and how long a full round takes.

## Trust per kind of fact

- A table holds how often each source was right for each kind of fact, how many were checked, and when. It is filled from the hand checks already made, and from new ones.
- **It replaces the hand-written list of facts that aren't told.** A kind of fact that hasn't been checked, or misses the gate (5% wrong or less), isn't told from that source.
- Such facts are still useful as leads: something to look up, never something to say.
- Two sources that copy each other count as one.
- A user's "that's wrong" starts a check. It never changes the table by itself.
- An admin can turn a source off for a kind of fact, or on although it misses the gate. An override is logged, shown as an override, and every answer that rests on it says that the source is often wrong for this.

## Several sources that agree

- A fact from one source is said with that source's name. It counts as confirmed when a second, independent source says the same.
- **Five pages that copy each other are one source.** They count as one when they share wording, cite each other, or both credit the same origin. Many sites repeat Wikipedia. When it can't be told, they count as one.
- What counts as reputable comes from the trust table, not from how a site looks: how often it was right when checked. A new site starts as a lead only. The repo admin can add and remove sites.
- When sources disagree, say so and name them. The most common answer doesn't win by numbers.
- **What is kept:** the fact, in peeso's own words, with a link to where it was read. Never the page's text. A site is skipped when its robots.txt or its terms forbid automated reading, and databases keep their own licence conditions. This is a working rule, not legal advice: it needs a lawyer's review before peeso is ever sold.

## Noticing gaps

A gap is specific: a subject, a kind of fact and a period. The historian looks for:

- a fact with no beginning or no end;
- a hole between two facts that should follow each other;
- two facts that overlap when only one can be true;
- something that ended with nothing after it;
- sources that disagree;
- facts past their check date.

## Researching like a person would

1. Write down exactly what is missing.
2. Look in what peeso already has.
3. Read the subject's own page, its fact box first.
4. Follow a clue from there: a predecessor or successor named on the page has a page of its own.
5. Look for a second, independent source, and for evidence against the answer as well as for it.
6. Fill the gap with its credit, or write down what was tried and wait longer before trying again.

It uses the page reader peeso already has. The browser in PLAN-computer-use.md can take that place later, for pages the reader can't handle. Nothing here waits for it.

Limits, all of them settings: 3 pages for each gap, 20 gaps a day, most-asked first, with older ones slowly moving up. It works only when peeso is idle and pauses at once for a message. When a question is waiting for the answer, it goes first.

It searches only when the repo admin has turned that on. In a chat it can also offer: "I know when it began but not when it ended. Would you like me to find out?"

## What it never does

- Send anything but the public name of the thing. Never the question, and nothing from personal memory.
- Research a private person, or anything from personal memory. The rules for living people and anyone under 18 stay as they are.
- Fill a gap by guessing. No dates worked out from other dates, unless said as such ("between 1890 and 1901").
- Use a neural network, or a new service or database. It is an append-only log beside the almanac, in the existing files.

## Admins

All of this is in the control panel (PLAN-control-panel.md) as well as on the command line. They can see the gaps and why each one is there, add or drop one, pause it all, read any fact's history, and mark a fact right or wrong. What came from one person's questions stays with that person.

## How it fits with the rest

- The **almanac** stays the fast, read-only lookup. The historian's log lies over it.
- **`online`** does the fetching and reading. There is no second web path.
- The **membrane** experiment planned its own web research ("seek") and its own expiry of conclusions. It should use the historian for both, so they are built once. A conclusion goes stale when a fact it stands on ends or changes.

## Stages

Each stage is one pull request, stops for review, and is off by default until its gate is met.

1. **Time on facts.** Periods, "unknown" against "still going", what replaced what. First use: countries and states that no longer exist, read from the page's fact box.
   *Gate:* 60 fresh former states and their successors checked by hand, 5% wrong or less. 60 current or disputed places: none called former.
2. **Trust table.** Move every finished check into it and remove the hand-written list.
   *Gate:* the same facts are told as before, except where a check says otherwise.
3. **Gaps, research and several sources.**
   *Gate:* hide known beginnings, ends and successors, let it find them, and count right, wrong (5% of those filled or less) and not found. Private words sent: none. Pages planted as copies of each other never count as two sources.
4. **Live checks and checking again.** Changeable facts are checked before they are said; fixed ones on the user's schedule.
   *Gate:* change a seeded set of facts at a test source: every change is noticed, and nothing old is said as current. Cut the internet: every changeable fact is said with its date. Report how long live answers take.

Answers from memory keep the answering budget: 0.5 ms in the middle, 5 ms at the 95th percentile.

## The honest limit

It will be good at anything a fact box states: dates, successors, capitals, office holders. It will often fail when the answer is only in ordinary prose, because reading prose without a language model is still peeso's weakest skill. Then it says what it tried and that it doesn't know.
