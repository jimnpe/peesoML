# PLAN: natural chat

Status: planned, not built. The code name is **ear** (switch `PEESO_EAR=on|off`).

## The goal

Talking with peeso should feel like talking with a good chat assistant: ramble, mistype, change your mind halfway, say "that one", and it still gets it. The differences that remain are the ones made on purpose: it doesn't make things up, it names its sources, and it says when it isn't sure.

Three things get in the way today: it misses many wordings, "I don't know" is often a dead end, and nobody can see how a message was understood.

It ties together what exists or is planned, and doesn't replace it:

- **PLAN-low-compute-understanding.md** (built): wordings, follow-ups, the small grammar, the classifier, close words.
- **PLAN-mannerisms.md:** sarcasm, slang and hints. Its readings become candidates here (part 2).
- **PLAN-conversation.md:** what to say and how. Part 5 here says which of it comes first.

No language model, no transformer and no new service. PRINCIPLES.md applies unchanged.

## 1. Clean up what was said, inside only

> **Typed:** "um so like I was wondering, when was, no wait, who started youtube"
> **Heard:** "who started YouTube"

- **The chat always shows the person's own words.** The cleaned version is only for peeso, and it never says "you asked" about words that weren't typed.
- It takes out filler, false starts and repeats, and follows a change of mind ("on Friday, no, Saturday").
- It finds the question in a long message, and splits a message that asks two things or tells something and asks something.
- **What is never taken out:** "not", "never" and "without", numbers, names, quoted text, and doubt ("I think", "maybe"). "Like" and "so" go only where they are filler: "what is water like" keeps its "like".
- When unsure whether something is filler, it stays.
- **The crisis check reads the original as well as the cleaned text,** and the original comes first.

## 2. Choose the most likely meaning

Every reading that is possible becomes a candidate: as typed, with likely typos mended, with "it" filled in, a slang reading, a hint read as a request. Each gets points for:

- how close it is to what was typed;
- how well it fits what the chat is about;
- the person's own words ("cooked" means broken), from what they taught it;
- whether the words fit together at all (a server can be down; a river can't be rebooted).

Then:

| | What it does |
| :--- | :--- |
| One is clearly ahead | Answers it |
| Ahead, but not by much | Answers, and says how it took it: "Taking 'it' as the NAS: …" |
| Two are close | Asks one short question with both |
| None is good | See "No dead ends" |

- **Having an answer ready is not a reason to pick a meaning.** Otherwise it would answer the question it likes instead of the one asked.
- For anything that deletes, forgets, sends or changes something, "ahead, but not by much" always asks.
- The points are fixed weights, set on a dev list. They can be read and explained.

## 3. See what peeso heard

For any reply, peeso can show:

- the message as it understood it;
- what "it", "that" or "there" stood for;
- which meaning it chose, and the one that came second;
- where it looked.

**Where:** "What did you hear?" works in every chat app and in the terminal. LibreChat can also fold out a model's notes above a reply; the first stage tests whether that fits. A click on a reply that opens a box needs a page of our own or a changed LibreChat, so it comes later.

A setting shows it `never`, `when it changed something` or `always`. A chat app that is sent this keeps it with the chat, and the docs say so. In a crisis chat none of it is shown or sent.

**It can be put right:** "no, I meant the band" answers again with that meaning. After that, peeso offers to remember it. A lesson belongs to that person only, and can be listed and deleted like any memory. It never changes a fact, and never the crisis check.

## 4. No dead ends

"I don't know" stays, and is never the whole reply. It comes with **one** next step, the first that fits:

1. **Not sure what was meant:** ask. "Did you mean the band or the film?"
2. **Something close is known:** say it, clearly as something else. "I don't know when they started. I do know they are a band from Boston."
3. **It can be looked up:** offer to, when looking things up is allowed.
4. **It was looked up already:** say where. "I read their Wikipedia page, and it doesn't say."
5. **None of these:** say what kind of thing is missing, and how to tell peeso the answer.

- What is close is never worded so that it sounds like the answer.
- Not the same sentence every time, and no second offer after a "no".
- It never sounds sorry for itself, and never keeps someone talking.

## 5. What else makes a chat feel whole

Most useful first. Everything is built from facts it has.

**Following along**
- "Tell me more", "shorter", "simpler", "why?", "give me an example", "say that again".
- "Go back to the drives": the subjects of this chat stay available, not only the last five questions.
- Wishes that hold for the rest of the chat: "keep it short", "no lists".
- Several questions in one message, all answered, in order.

**Fuller answers**
- Two or three facts joined into a short paragraph ("because", "but", "which means") where today there is one sentence. The answer comes first.
- "Compare X and Y" as a small table, with only what is known of both. A gap is shown as a gap.
- "Which is better?": what speaks for each, and what it depends on. No opinion made up.
- Lists, tables and steps where they help, plain sentences elsewhere.

**Using what it knows about the person**
- What they told it is used when it matters to the question, and it says so. Never to show off.

**Everyday jobs without a language model**
- Turning units, money sums, dates and times around; sorting or cleaning up a pasted list; counting words.
- Short messages from tested patterns ("tell Ana I'm ten minutes late"), shown before anything is done with them.
- A pasted text: its most important sentences, quoted as they are and called that, not a summary in new words.

**Manner**
- The same register as the person, without copying their mistakes.
- Not the same opening twice in a row, and no filler praise ("great question").
- "What can you do?" is answered from what is switched on, never from a fixed text.
- **No pretended typing or thinking time.** Quick is a strength.

## What stays different on purpose

- It never invents a fact, a source, an opinion or a memory.
- It says that it is peeso, and doesn't claim to be a person or a language model.
- It doesn't write essays, stories or long code. It says so plainly and offers what it can do.
- Answers about people, crisis replies, credits and content levels follow the rules they follow today.

## Measuring it

- **Messy messages:** fresh, seeded draws of real spoken-style and mistyped questions, licence checked, plus a set written by friends. Scored once. Report right, asked, "I don't know" and **confidently wrong** (5% of those answered or less, and never more than before).
- **Meaning kept:** a cleaned message with a lost "not", number or name counts as wrong. None allowed on the held-out set.
- **Clean messages** get exactly the same answers as before.
- **Dead ends:** the share of "I don't know" replies without a next step (none), and how often the step was any use, judged by hand.
- **Blind comparison:** people read short chats, before and after, without knowing which is which, and say which they would rather have and why. Two chats with an ordinary chat assistant are mixed in as a yardstick.
- **Never measured as success:** how long people keep talking.
- **Speed:** the rules in DECISIONS.md, compared with `main`.

## Stages

Each stage is one pull request, stops for review, and stays off until its gate is met.

1. **No dead ends, and "What did you hear?"** Both use what peeso already notes about each answer.
2. **Cleaning up what was said.**
3. **Choosing the meaning,** with "no, I meant …" and lessons.
4. **Following along:** more, shorter, simpler, back to, several questions.
5. **Fuller answers:** joined facts and comparisons (the content plan from PLAN-conversation.md, stage 3).
6. **Everyday jobs and manner.** Slang and hints join as their modules from PLAN-mannerisms.md are built.

## The honest limit

In everyday questions, follow-ups and small jobs it can come close to a chat assistant built on a language model, and be quicker. In open conversation about anything at all it won't: it can only say what it has facts for, and a wording far from everything it knows will still end in a question back. This plan makes that moment useful instead of a wall. It doesn't make it go away.
