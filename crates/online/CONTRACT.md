# `online` Crate Contract

Reads single web pages on request, keeps facts only, and quarantines them in a removable
`online.hdc` overlay labelled "read online". Online is a bonus: nothing else needs this crate.

## Inputs
- A URL jim asks for (`peeso-cli online read`), or saved HTML pages (`online test-pages`).
- The concept images (ConceptNet, Wikidata) through the `wonder` matcher, read-only.

## Outputs
- `online.hdc` (rebuilt from the records) with `.names`, `.edgecredits`, `.source`, and
  `online.hdc.records`: one line per fact with relation, concepts, URL, page title, site, date
  fetched, licence, status (unconfirmed / confirmed by N sites / approved).

## Interfaces
- `fetch::Fetcher` (`HttpFetcher`): polite GET — robots.txt, 5 s per site (or Crawl-delay),
  clear User-Agent, timeouts, 2 MB limit, HTML only.
- `extract::MainText` (`Trafilatura`, trafilatura-rust `=0.2.0`): page → main text + metadata.
- `patterns::raw_facts`, `concepts::map`, `store::Store` (add, approve, edit, delete, trusted).

## Forbidden Operations
- **Never store page text**: no sentence, paragraph or span is written to any file; raw text
  is dropped after extraction.
- **Never write a base image** (`base.hdc`, `conceptnet.hdc`, `wikidata.hdc`, `personal.hdc`).
- Never crawl, never follow links on its own, never fetch what robots.txt disallows, never
  send personal details.
- A fact is used in an answer only with its credit; it counts as trusted only when approved or
  given by 2+ independent sites.
- No neural networks, no LLMs.
