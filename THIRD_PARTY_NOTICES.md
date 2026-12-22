# Third-party notices

Every outside crate, service and dataset peesoML uses, with its licence and where it is used.
peesoML itself is AGPL-3.0 (see LICENSE). Notices each licence requires are kept below.

## Services

| Name | Terms | Where it is used |
|---|---|---|
| Wikidata Query Service (query.wikidata.org) | Wikimedia Terms of Use and the WDQS User-Agent and rate-limit policy | `peeso-cli wikidata-fetch` only: bounded SPARQL queries, one every 5 s, with a clear User-Agent; answers cached locally so builds run offline |
| Project Gutenberg official mirrors (gutenberg.pglaf.org) and offline catalog | Project Gutenberg terms; no crawling | `wonder fetch` |
| Amazon S3 (ConceptNet downloads) | download only | fetching the ConceptNet 5.7 dump for `compile-conceptnet` |
| English Wikipedia pages by title (en.wikipedia.org/wiki/…) | Wikimedia Terms of Use; robots.txt obeyed (its search API under /w/ is disallowed, so not used) | `chat --search`: one page per question on "I don't know", lead sentences only |
| ArchWiki OpenSearch API (wiki.archlinux.org/api.php) | ArchWiki terms; allowed by its robots.txt | `chat --search`: one query per question, the concept alone |
| Backblaze B2 download of Drive Stats (f001.backblazeb2.com) | Backblaze's Drive Stats terms (below) | downloading the quarterly zips for `peeso-cli watch slice`; nothing is uploaded |
| Wikimedia dumps (dumps.wikimedia.org) | Wikimedia Terms of Use; the official bulk route (no page-by-page fetching) | `converse-data --simplewiki`: one download of the Simple English Wikipedia articles dump (`simplewiki-latest-pages-articles.xml.bz2`, 2026-12-02) |
| Hugging Face (huggingface.co, us.aws.cdn.hf.co) | Hugging Face Terms of Service | one download of OpenAssistant oasst1's `2023-04-12_oasst_ready.messages.jsonl.gz`, its LICENSE and README |
| Any web page jim asks for (`peeso-cli online read`, `online save-page`) | the site's own terms and its robots.txt | `online`: single pages on request, robots.txt obeyed, one request per site every 5 s, HTML only, 2 MB limit; page text is thrown away after extraction, only facts are kept with URL, title, site, date and licence |

## Datasets

| Name | Licence | Where it is used |
|---|---|---|
| Wikidata (IT and computing subset) | CC0 1.0 (public domain dedication); no notice required, every fact still credits its item ID and statement ID | `wikidata.hdc` (`compile-wikidata`), answers |
| ConceptNet 5.7 | CC BY-SA 4.0 (some assertions CC BY 4.0); credit per fact | `conceptnet.hdc`, answers, `wonder` |
| WordNet 3.0 (as packaged by NLTK) | WordNet 3.0 licence | `<image>.senseranks` (`peeso-cli sense-ranks`), `<image>.wordclasses` (`peeso-cli online word-classes`), `converse-data --wordnet` (articles, mass nouns, plurals and names in the conversational engine's generated wording) |
| W3C RDF, RDFS and OWL vocabularies (`lod_bootstrap/rdf`) | W3C Document/Software licence; recorded as "unknown" in the image's `.source` because the LOD catalog names none | `lod_base.hdc` |
| Project Gutenberg books | public domain in the USA; text is never stored | `wonder` |
| English Wikipedia pages (online facts and the 30 saved test pages) | CC BY-SA 4.0 (text); facts extracted from them are credited with page title, URL and date | `online.hdc`; the saved test pages are kept outside the repository (`/mnt/project-files/knowledge-online/pages/`) and are never committed |
| ArchWiki pages (online facts and saved test pages) | GNU FDL 1.3 or later | as above |
| Backblaze Drive Stats (hard drive test data), 2023 Q1–Q4, 4 drive models | Backblaze's terms: cite Backblaze as the source; you are solely responsible for how you use the data; you may sell derivative works based on the data, but you may not sell the data itself (no named licence) | `watch` (`peeso-cli watch slice` / `watch run`): `watch.hdc` holds only counted facts, credited to the dataset; the zips and the slice are kept outside the repository and are never committed or shipped |
| Simple English Wikipedia (articles dump, lead sentences) | CC BY-SA 4.0 (text) | `converse-data`: lead sentences whose extracted fact covers the whole sentence become conversational-engine training pairs, each credited with its article title and URL; the pairs are kept outside the repository and never committed; the model trained on them is credited below |
| English Wiktionary (articles dump, noun headers only) | CC BY-SA 4.0 | `examples/countability.rs` reads the `enwiktionary-latest-pages-articles.xml.bz2` dump (2026-12-22) once and keeps, per lower-case word, only its countability class (counted, uncountable, both, plural only) and whether its first English part of speech is an adjective or a verb; no definitions or text are kept; the uncounted words go with the model as `countability.tsv` (facts about words, kept outside the repository) |
| ConceptNet 5.7 surface text | as ConceptNet above (per assertion CC BY 4.0 or CC BY-SA 4.0) | `converse-data`: one-fact training pairs and the article table (how each concept is written: "a dog", bare "water") |
| OpenAssistant Conversations, oasst1 (2023-04-12 ready export) | Apache-2.0 (dataset card `license: apache-2.0`, LICENSE file checked 2026-12-20; no NOTICE file) | `converse-data --oasst`: short assistant replies to greetings, thanks and goodbyes, filtered; kept outside the repository |
| NixOS Wiki and Node.js "Learn" pages (held-out test pages) | as each page states; the pages name none in their metadata, so facts record "unknown" | held-out test set only, kept outside the repository |

**ConceptNet** — "This work includes data from ConceptNet 5, which was compiled by the
Commonsense Computing Initiative. ConceptNet 5 is freely available under the Creative Commons
Attribution-ShareAlike license (CC BY SA 4.0) from https://conceptnet.io."

**WordNet 3.0** — "WordNet Release 3.0 This software and database is being provided to you, the
LICENSEE, by Princeton University under the following license. By obtaining, using and/or copying
this software and database, you agree that you have read, understood, and will comply with these
terms and conditions.: Permission to use, copy, modify and distribute this software and database
and its documentation for any purpose and without fee or royalty is hereby granted, provided that
you agree to comply with the following copyright notice and statements, including the disclaimer,
and that the same appear on ALL copies of the software, database and documentation, including
modifications that you make for internal use or for distribution. WordNet 3.0 Copyright 2006 by
Princeton University. All rights reserved. THIS SOFTWARE AND DATABASE IS PROVIDED "AS IS" AND
PRINCETON UNIVERSITY MAKES NO REPRESENTATIONS OR WARRANTIES, EXPRESS OR IMPLIED. BY WAY OF
EXAMPLE, BUT NOT LIMITATION, PRINCETON UNIVERSITY MAKES NO REPRESENTATIONS OR WARRANTIES OF
MERCHANT- ABILITY OR FITNESS FOR ANY PARTICULAR PURPOSE OR THAT THE USE OF THE LICENSED SOFTWARE,
DATABASE OR DOCUMENTATION WILL NOT INFRINGE ANY THIRD PARTY PATENTS, COPYRIGHTS, TRADEMARKS OR
OTHER RIGHTS. The name of Princeton University or Princeton may not be used in advertising or
publicity pertaining to distribution of the software and/or database. Title to copyright in this
software, database and any associated documentation shall at all times remain with Princeton
University and LICENSEE agrees to preserve same."

**Backblaze Drive Stats** — "The Drive Stats dataset is open source and available for you to
download below, all we ask is the following: Cite Backblaze as the source if you use the data,
Accept that you are solely responsible for how you use the data, You may sell derivative works
based on the data, but You can not sell the data itself to anyone; it is free."
(https://www.backblaze.com/cloud-storage/resources/hard-drive-test-data, read 2026-12-19.)
Source: Backblaze Drive Stats, https://www.backblaze.com/cloud-storage/resources/hard-drive-test-data.

**Wikipedia** — text is available under the Creative Commons Attribution-ShareAlike 4.0
License; each online fact names the article, its URL and the date it was read.

**Simple English Wikipedia** — the conversational engine's training pairs include sentences from Simple
English Wikipedia articles (https://simple.wikipedia.org), available under the Creative
Commons Attribution-ShareAlike 4.0 License. Every pair keeps its article's title and URL.

**OpenAssistant oasst1** — "OpenAssistant Conversations" by LAION and the OpenAssistant
contributors (https://huggingface.co/datasets/OpenAssistant/oasst1), licensed under the
Apache License, Version 2.0.

**ArchWiki** — content is available under the GNU Free Documentation License 1.3 or later;
each online fact names the page, its URL and the date it was read.

**Wikidata** — CC0 1.0 Universal: no attribution is required. peesoML credits it anyway
("Wikidata (CC0 1.0) [Q… P… statement Q…$…]").

## External tools (run, not linked or shipped)

| Tool | Licence | Where it is used |
|---|---|---|
| bzip2 (`bzcat`, https://sourceware.org/bzip2/) | bzip2 licence (BSD-style) | `converse-data --simplewiki` unpacks the Wikipedia dump by running `bzcat` |
| smartmontools (`smartctl`, https://www.smartmontools.org) | GPL-2.0-or-later | `peeso-cli watch drives` runs `smartctl --scan -j` and `smartctl -j -a <device>` as a separate program the user installs; read-only (it only reads SMART data); peesoML parses its JSON output and does not include or link its code |

## In the container image (`docker/Dockerfile`, shipped as Debian packages, not linked)

The image ships these unmodified Debian 13 (trixie) packages next to peesoML's binaries. Each
keeps its own licence and copyright files under `/usr/share/doc/<package>/` in the image; the
exact source of every package version is available from Debian (https://sources.debian.org,
https://snapshot.debian.org).

| Package | Licence | Why it is in the image |
|---|---|---|
| `debian:trixie-slim` base (Debian 13) | various free licences, per package | the runtime base image |
| smartmontools | GPL-2.0-or-later | `watch drives` runs `smartctl` (read-only); given the `cap_sys_rawio` file capability |
| tini | MIT | PID 1: forwards signals and reaps processes |
| curl | curl licence (MIT-style) | the optional ConceptNet and Backblaze downloads in `build-base` |
| unzip (Info-ZIP) | Info-ZIP licence | reading the Backblaze zips in `build-base watch` |
| ca-certificates | MPL-2.0 (certificates), GPL-2.0-or-later (scripts) | HTTPS for online search and downloads |

## Build, release and test tools (not shipped)

| Tool | Licence | Where it is used |
|---|---|---|
| `rust:1-slim-trixie` image (Rust toolchain on Debian) | MIT / Apache-2.0 (Rust); Debian packages as above | the image's build stage; `gcc-*-linux-gnu` cross compilers (GPL-3.0-or-later, build only) |
| googleapis/release-please-action v5.0.4 | Apache-2.0 | `.github/workflows/release.yml`: release PR, changelog, tag, GitHub release |
| actions/checkout v7.0.1 | MIT | all workflows |
| dtolnay/rust-toolchain | MIT or Apache-2.0 | CI: installs Rust and clippy |
| docker/setup-buildx-action v4.4.1, docker/build-push-action v7.4.0, docker/login-action v4.8.0, docker/metadata-action v6.2.0 | Apache-2.0 | CI test build and the release image build and push |
| GitHub Container Registry (ghcr.io) | GitHub Terms of Service | hosts the released images |
| gitleaks v8.30.1 (release binary, SHA-256 checked) | MIT (checked in its LICENSE) | CI `secret-scan`: scans each pull request's commits for secrets |
| actions/cache v6.1.0 (restore and save) | MIT | `anti-cheat-full.yml`: keeps the ConceptNet dump, training books and pool books between runs |
| QEMU user-mode (`qemu-user`, Ubuntu package) | GPL-2.0 | CI: runs the binaries on emulated baseline CPUs |

## Rust crates (direct dependencies)

| Crate | Version | Licence | Where it is used |
|---|---|---|---|
| ureq | 3.6 | MIT OR Apache-2.0 | HTTPS client: `wonder` fetch, `wikidata` fetch, `online` fetch |
| legible | =0.5.1 (pinned) | Apache-2.0 (checked in its Cargo.toml and LICENSE; no NOTICE file) | `online`: Readability fallback (`online::extract::Legible`), used when trafilatura-rust finds under 500 characters |
| trafilatura-rust | =0.2.0 (pinned) | Apache-2.0 (checked in its Cargo.toml and LICENSE) | `online`: main-text and metadata extraction, behind `online::extract::MainText` |
| serde_json | 1 | MIT OR Apache-2.0 | `watch`: reads `smartctl -j` output in `peeso-cli watch drives` (already in the tree through legible); `peeso-converse`: frames and pairs as JSON |
| serde (derive) | 1 | MIT OR Apache-2.0 | `peeso-converse`: the meaning frame (already in the tree through legible) |
| csv | 1.4 | Unlicense OR MIT | `wonder` catalog |
| bzip2 | 0.6 | MIT OR Apache-2.0 | `wonder` (Gutenberg RDF dump) |
| tar | 0.4 | MIT OR Apache-2.0 | `wonder` (Gutenberg RDF dump) |
| flate2 | 1.1 | MIT OR Apache-2.0 | `peeso-cli` (ConceptNet `.csv.gz`), `wonder`, `peeso-converse` (`converse-data`: the ConceptNet dump and oasst1) |
| candle-core, candle-nn | =0.11.1 (pinned), default features off | MIT OR Apache-2.0 | `peeso-converse`: the conversational engine network (CPU only). Their tree adds gemm and pulp (MIT), safetensors and tokenizers (Apache-2.0; tokenizers comes with candle-core and is not used), rayon, half, rand (MIT OR Apache-2.0); esaxx-rs without its C++ part |
| libc | 0.2 | MIT OR Apache-2.0 | `storage-mmap` and `snn-kernel` (mmap, mlock) |

**trafilatura-rust** (Apache-2.0) — NOTICE, kept as required:

> trafilatura-rust
> Copyright 2026 Vinh Cao
>
> This product is a Rust port of trafilatura (https://github.com/adbar/trafilatura),
> Copyright Adrien Barbaresi and contributors, licensed under the Apache License, Version 2.0.
> The extraction logic, rules, defaults and test expectations derive from that project.

Its dependencies: html5ever 0.40 (MIT OR Apache-2.0), web_atoms 0.3 (MIT OR Apache-2.0),
regex 1 (MIT OR Apache-2.0), chardetng 1 (Apache-2.0 OR MIT), encoding_rs 0.8 ((Apache-2.0 OR
MIT) AND BSD-3-Clause), psl 2 (MIT/Apache-2.0), blake2 0.11 (MIT OR Apache-2.0). Its optional
decompression features are off.

legible's dependencies: html5ever (MIT OR Apache-2.0), memchr (Unlicense OR MIT), smallvec,
tendril, url, serde, serde_json, thiserror (MIT OR Apache-2.0). legible is a port of
Mozilla's Readability.js (Apache-2.0).

Transitive crates are listed with their licences in `Cargo.lock`'s registry metadata; all
come under the MIT, Apache-2.0, ISC, BSD or Unicode licences chosen by their authors.
