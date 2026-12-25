# `online` Crate Contract

Reads single web pages on request, keeps facts only, and quarantines them in a removable
`online.hdc` overlay labelled "read online". Online is a bonus: nothing else needs this crate.

## Inputs
- A URL the repo admin asks for (`peeso-cli online read`), or saved HTML pages (`online test-pages`).
- The concept images (ConceptNet, Wikidata) through the `wonder` matcher, read-only.
- `<image>.wordclasses` (WordNet 3.0 word classes, `peeso-cli online word-classes`): both
  sides of a fact must be noun phrases with a noun head.

## Outputs
- `online.hdc` (rebuilt from the records) with `.names`, `.edgecredits`, `.source`, and
  `online.hdc.records`: one line per fact with relation, concepts, URL, page title, site, date
  fetched, licence, status (unconfirmed / confirmed by N sites / approved).

## Interfaces
- `fetch::Fetcher` (`HttpFetcher`): polite GET — robots.txt, 5 s per site (or Crawl-delay),
  clear User-Agent, timeouts, 2 MB limit, HTML only.
- `extract::MainText` (`Trafilatura`, trafilatura-rust `=0.2.0`; `Legible`, legible `=0.5.1`;
  `WithFallback`, the second when the first finds under 500 characters): page → main text + metadata.
- `disambig`: detects disambiguation pages and picks a listed link by shared words, or none.
- `patterns::raw_facts` (six rules; the "if X, then Y" rule was dropped), `concepts::concept`, `words::WordClasses`, `store::Store` (add, approve, edit, delete, trusted).

- `lead::lead_facts`, `read::read_lead`: lead-sentence facts (Wikipedia and ArchWiki only).
- `search::Provider` (`Wikipedia` by title, `ArchWiki` OpenSearch) and `search::search`: one
  page per provider per question; every query logged to `<overlay>.search.log`.

- `country::look_up` (in a crisis with no country set, and `chat --locate`): the country code of this machine's public IP address from
  api.country.is. Nothing is added to the request and the address in the answer is dropped.

## Forbidden Operations
- **Never store page text**: no sentence, paragraph or span is written to any file; raw text
  is dropped after extraction.
- **Never write a base image** (`base.hdc`, `conceptnet.hdc`, `wikidata.hdc`, `personal.hdc`).
- Never look up the country except in a crisis with none set (unless switched off) or when asked
  (`--locate`). That request alone has a generic User-Agent, so it doesn't say whose it is.
- Never search unless asked (`--search`, a yes to the offer) and the answer would be "I don't know"; never send
  anything but the concept.
- Never crawl, never follow links on its own, never fetch what robots.txt disallows, never
  send personal details.
- A fact is used in an answer only with its credit; it counts as trusted only when approved or
  given by 2+ independent sites.
- No neural networks, no LLMs.
