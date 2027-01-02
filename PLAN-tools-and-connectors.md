# PLAN: tools and connectors

Status: planned. Build in stages, stopping after each one for review. Follow PRINCIPLES.md and DECISIONS.md. Package tracking has its own plan (PLAN-package-tracking.md).

## Rules for every tool and connector

- **Offline first.** Anything that can be worked out locally is worked out locally. Network connectors are a bonus, and peesoML must still work without them.
- **Code, not guesses.** Instant answers (maths, dates, units) are computed by real code, never by the knowledge graph or a network. If a tool can't answer exactly, it says so.
- **Off until set up.** Every connector is switched off until the user turns it on and adds what it needs.
- **Read-only by default.** Anything that changes things needs a permission the user grants on purpose.
- **Audit trail.** Every connector call and every action is logged with: the time, the connector, what was asked, what was sent, the result, which question or command caused it, and whether it was confirmed. `peeso-cli audit` lists and searches the log. Users can see everything, in line with the auditable rule.
- **Secrets.** Tokens, keys and private links are stored encrypted and never logged, shown or committed.
- **Licences.** Every outside service, dataset and library gets an entry in THIRD_PARTY_NOTICES.md and a line in DECISIONS.md, with its terms checked first.
- **Tests never need the network.** Connectors are tested against recorded responses.

## Stage 1: offline instant answers

Built in. No network, no accounts. Question types are recognised before the knowledge graph is searched.

- **Calculator:** + − × ÷, powers, roots, percentages and brackets ("300 divided by 2", "15% of 80"). Use exact or decimal arithmetic, never floating-point surprises in answers.
- **Unit conversion:** length, weight, volume, temperature, speed, area, data sizes (MB to GB, with both 1000- and 1024-based units, labelled), time.
- **Date and time:** countdowns ("how many minutes until 5 pm Friday"), date maths ("what's the date in 90 days"), days in a year or month, leap years, day of the week, week numbers.
- **Time zones:** "what time is it in Tokyo", using the bundled IANA time zone database.
- **Timers and stopwatch:** start, stop, list and cancel, with an alert when a timer finishes.
- **Sunrise and sunset:** calculated offline from a location the user sets once.
- **Public holidays:** from an openly licensed, bundled holiday dataset (licence checked first), for the user's chosen country.
- **Dictionary and spelling:** definitions from WordNet (already bundled), plus spelling suggestions from the existing fuzzy matcher. Wiktionary can be added later after a licence check.
- **Fun tools:** flip a coin, roll dice ("roll 2d6"), pick a random number. A metronome waits for the app, since it needs sound.

Gate: every tool has exact-answer tests, including edge cases (leap years, time-zone changes, dividing by zero). None of the existing 20 questions or dev-list answers may change.

## Stage 2: local and free connectors

- **Calendar (ICS, read-only):** the user pastes their calendar's private ICS link (Google, Outlook and others all provide one). peesoML fetches it every few minutes, so updates appear on their own. It answers "what's on today", "when's my next meeting" and "am I free Thursday afternoon". The link is stored encrypted. OAuth comes later (it's in IDEAS.md).
- **Home Assistant (local API):** uses a long-lived access token the user creates in Home Assistant. It runs over the local network only.
  - Reading states: "is the garage door open?", "what's the temperature inside?"
  - Controlling devices: allowed once switched on, with every action in the audit trail.
  - Confirm first: locks, garage doors, alarms and anything else the user marks as sensitive always need a yes before acting. Lights and similar devices can act straight away. The user can edit both lists.
- **Weather (Open-Meteo):** a free API with no key. Current conditions and the forecast for the user's set location. Check and log its terms and attribution. Cache results so repeated questions don't hit the network.
- **Flights (OpenSky Network):** free for personal and research use. Check its terms first. Flight status and "what's flying overhead".
- **Offline search (Kiwix):** search local ZIM files (Wikipedia, Stack Exchange and others) through kiwix-serve or a library, with no internet needed. These feed the existing pipeline: lead-sentence extraction, the quarantine, then answers with credit. Zimit can turn other websites into ZIM files, through the licence gate.

## Stage 3: adding sources, and the licence gate

- **Add a source:** `peeso-cli source add <url or repo>` covers GitHub repositories (cloned), documentation sites such as Microsoft Learn (many have public GitHub repos), and Kiwix or Zimit archives.
- **Licence gate,** checked before anything is read:
  - **GitHub:** the LICENSE file and the repository's SPDX licence tag.
  - **Websites:** licence markers in the page (`rel="license"` links, Creative Commons tags, schema.org licence fields) and any licence or terms page linked from the site.
  - The licence found is then checked against the lists in [CONTRIBUTING.md](CONTRIBUTING.md#licence-policy):
    - **Allowlist** (public domain, CC0, Unlicense, MIT, BSD, ISC, Zlib, Apache-2.0, CC BY 3.0/4.0): accepted, recorded with the source and shown in credit.
    - **Allowed with conditions** (CC BY-SA, GNU FDL, LGPL, MPL, GPL, AGPL, ODbL): accepted with its conditions recorded (credit, share-alike, kept in its own file). AI model and output licences, and custom data terms, are held for review, case by case.
    - **Blocklist** (any NC, any ND, research-only or academic-only, no licence stated, site terms that forbid reuse or AI training): refused, with the reason shown, unless the user has turned on the danger zone below.
  - **Re-uploads** inherit the original licence, so the original source is the one checked.
  - **Unknown or unclear:** the source is held for review. It never guesses. What peesoML itself ships or trains on is held for the repo admin. On a user's own device, the user is asked.
- **Danger zone (off by default):** a setting under Advanced. While it's on, the user may import any source, whatever its licence or site terms. Turning it on shows this notice, which the user must accept:

  > "This is not supported and we don't recommend it. Sources added this way have no confirmed licence and are for your personal use only. You're responsible for how you use them."

  - Everything imported this way is tagged "licence unverified/personal" in credit and in `peeso-cli memory`.
  - It is never exported, never put in a shared knowledge pack, and never used to train anything peesoML ships.
  - It still goes through the fairness check, the slur safety net and the account's content levels.
  - Every import and every change to the setting is recorded in the audit trail.

## Stage 4: peesoML's own API, plus custom connectors

- **Local API:** an HTTP API on the home server, so other tools can use peesoML. It covers ask, memory (list, search, edit, delete), audit, connector status, and running commands (subject to the same confirm-first rules).
  - Every request needs a token. It's only available on localhost and over WireGuard, never exposed to the open internet.
  - Every request goes into the audit trail.
- **Custom connectors:** each connector is a plugin with a manifest listing its name, what it does, the permissions it needs (read, act, network hosts) and its licence. Connectors run sandboxed, as the plugin plan describes, and can be removed cleanly.
- **MCP support:** peesoML can use existing MCP servers as connectors, with the same permissions, audit and licence rules, and can also offer itself as an MCP server so other tools can query it.

## Stage 5: live data that needs keys

These use the same setup-card pattern as package tracking: the site, how to get a free or paid key, where to paste it, stored encrypted, and off until added.

- Stock prices
- Sports scores
- Currency rates. A free source may exist, so check first. Until then, conversions say what date their rates are from.

## Later: the app

A desktop and phone app that talks to the home server over WireGuard. It can send commands from the phone, show setup cards for connectors, and show the audit trail and memory.
