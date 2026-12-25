# peesoML principles

One rule per line. If a task conflicts with one of these, stop and ask the repo admin.

## What it is
- peesoML is a brain-inspired personal AI that runs on a CPU. No LLMs anywhere, and no transformers in its thinking: facts, reasoning, routing, understanding what is asked, deciding what to say and phrasing it.
- Transformers are allowed only as senses and voice (speech to text, text to speech, seeing), as optional plugins that can be removed. They turn a signal into words or labels, or finished words into sound. They never add a fact, choose an answer or change its wording.
- Small, CPU-friendly neural networks are allowed only in their own separate crates. Those crates depend on HDC, never the other way round. The HDC core and `wonder` stay free of neural networks.
- It must run on low-end hardware. Builds target a portable baseline CPU, and faster code paths are picked at runtime.

## Honesty
- If nothing resonates strongly enough, it says it doesn't know. It never guesses.
- Every learned idea keeps its sources. It never invents a source, and when it has none, it says "unknown".
- The HDC memory has the final say on what's true. A network can only phrase answers, and its output is checked against the HDC concepts before it is used.
- Causes are labelled by how it knows them: read (from the base graph), observed, or tested.
- Auditable and accountable: users can see, search, edit and delete everything it knows about them, with where it came from.

## Respect for sources
- Book text is never stored. It keeps concept vectors, counts and source IDs only.
- Books come from Project Gutenberg's official mirrors and catalog, never by crawling the site.
- Every licence is respected in everything peesoML ships, fetches or shares. Material a user imports themselves through the danger zone is their own responsibility, stays personal, and is never shipped or shared.
- CC BY-SA sources are credited.

## The user
- peesoML is for adults only (18+). Setup and every account need a logged 18+ confirmation (self-confirmed, or by the admin for household accounts). No age bands, no accounts for minors. It does not verify ages and is not designed or tested for children.
- Profanity and adult-factual content (frank health, anatomy and relationship facts) are each opt-in per account and off by default; shared voice devices stay at general unless an admin changes that device. Erotic, flirtatious or roleplay content is never produced, at any setting.
- Personal data stays on hardware the user owns. Anything sensitive is anonymized on the device before it leaves.
- Safety overrides privacy in crisis cases: when someone may be in danger and no country is set, peesoML may look up the country from the IP address to give the right helpline. Only that request leaves the device, never what was said. It is disclosed, logged, and can be switched off.
- Its wants are about tasks, never about the user. It never says it misses the user, never makes them feel guilty, and never tries to keep them talking.
- Empathy changes its tone. It is never used to persuade.
- Affect signals can be inspected ("why are you being careful?") and adjusted or switched off by the user.

## Structure
- Base files are read-only. Learned and personal layers live in separate files that can be removed without breaking anything else.
- Plugins run sandboxed, declare their permissions, keep their own overlays, and must be removable cleanly.
- The network learns only from replays that the HDC memory selects, never from live input.

## How we build
- Build in phases. Stop after each one for review.
- When the direction changes, update the docs before writing code.
- Report results against baselines on held-out data. Never tune things just so they look good. Report bad results plainly.
