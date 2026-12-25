# Third-party notices

Every outside crate, service and dataset peesoML uses, with its licence and where it is used.
peesoML itself is AGPL-3.0 (see LICENSE). Notices each licence requires are kept below.

## Services

| Name | Terms | Where it is used |
|---|---|---|
| Wikidata Query Service (query.wikidata.org) | Wikimedia Terms of Use and the WDQS User-Agent and rate-limit policy | `peeso-cli wikidata-fetch` only: bounded SPARQL queries, one every 5 s, with a clear User-Agent; answers cached locally so builds run offline |
| Amazon S3 (asc-planetarynames-data.s3.us-west-2.amazonaws.com, the USGS gazetteer's own bucket) | download only | `peeso-base.sh solar`: one KMZ file per body, 52 in all |
| Project Gutenberg official mirrors (gutenberg.pglaf.org) and offline catalog | Project Gutenberg terms; no crawling | `wonder fetch` |
| Amazon S3 (ConceptNet downloads) | download only | fetching the ConceptNet 5.7 dump for `compile-conceptnet` |
| English Wikipedia pages by title (en.wikipedia.org/wiki/…) | Wikimedia Terms of Use; robots.txt obeyed (its search API under /w/ is disallowed, so not used) | `chat --search`: one page per question on "I don't know", lead sentences only |
| ArchWiki OpenSearch API (wiki.archlinux.org/api.php) | ArchWiki terms; allowed by its robots.txt | `chat --search`: one query per question, the concept alone |
| country.is (api.country.is; geolocation from Cloudflare and MaxMind GeoLite2) | Free, no key; its page says it is open source and keeps no logs; robots.txt obeyed | `chat`, in a crisis with no country set, and `chat --locate` (at most once a day): one request, which carries nothing but the connection's own IP address and a generic User-Agent |
| Wikimedia dumps (dumps.wikimedia.org): the English Wiktionary pages-articles dump | Wikimedia Terms of Use; download only | `peeso-cli fairness build-usage` (one download, read offline); the dump is kept outside the repository |
| Backblaze B2 download of Drive Stats (f001.backblazeb2.com) | Backblaze's Drive Stats terms (below) | downloading the quarterly zips for `peeso-cli watch slice`; nothing is uploaded |
| Wikimedia dumps (dumps.wikimedia.org) | Wikimedia Terms of Use; the official bulk route (no page-by-page fetching) | `converse-data --simplewiki`: one download of the Simple English Wikipedia articles dump (`simplewiki-latest-pages-articles.xml.bz2`, 2026-12-02) |
| Hugging Face (huggingface.co, us.aws.cdn.hf.co) | Hugging Face Terms of Service | one download each of OpenAssistant oasst1's `2023-04-12_oasst_ready.messages.jsonl.gz`, everyday-conversations-llama3.1-2k, Dolly 15k and HelpSteer2, and 100 seeded parts of 1 MB of UltraChat, with their READMEs |
| Kaggle (www.kaggle.com) | Kaggle Terms of Use | one download of the Context Driven Conversational Response Dataset, which was then rejected (DECISIONS.md, 2026-12-23) |
| Any web page the repo admin asks for (`peeso-cli online read`, `online save-page`) | the site's own terms and its robots.txt | `online`: single pages on request, robots.txt obeyed, one request per site every 5 s, HTML only, 2 MB limit; page text is thrown away after extraction, only facts are kept with URL, title, site, date and licence |

## Separate programs people run themselves

Not part of peesoML, not changed, not rebranded and not in its image. `deploy/librechat/compose.yaml`
names their official images, which Docker downloads from their makers.

| Name | Licence | Where it is used |
|---|---|---|
| LibreChat 0.8.9 (`librechat/librechat`) | MIT, Copyright (c) 2026 LibreChat | optional chat page in front of `serve --api` |
| MongoDB Community Server 8.0.20 (`mongo`) | Server Side Public License v1 (not an open-source licence by the OSI's definition; it bears on offering MongoDB itself as a service) | LibreChat's database |

## Datasets

| Name | Licence | Where it is used |
|---|---|---|
| Wikidata (items with at least 30 language links: dates, places, populations, capitals, authors, founders) | CC0 1.0; no notice required, every fact still credits its item ID and statement ID | `world.almanac` (`compile-wikidata --wide`), answers |
| Natural Questions, open version (nq_open, Google) | CC BY-SA 3.0 | tests only, on the local machine: questions drawn by seed to count what the almanac answers; nothing of it is in the repo |
| GooAQ (Allen Institute for AI) | Apache 2.0 | tests only, on the local machine: questions drawn by seed to count what the almanac answers; nothing of it is in the repo |
| Wikidata (IT and computing subset) | CC0 1.0 (public domain dedication); no notice required, every fact still credits its item ID and statement ID | `wikidata.hdc` (`compile-wikidata`), answers |
| Links between sources (experiment): ConceptNet 5.7 `ExternalURL` lines; Wikidata's WordNet 3.1 synset IDs (P8814) and interlingual index IDs (P5063); the synset IDs in the Open English WordNet 2026 XML file | As the sources themselves, listed in this file: CC BY-SA 4.0 (ConceptNet), CC0 1.0 (Wikidata), CC BY 4.0 (Open English WordNet) | `*.pairs.tsv` (`peeso-membrane own-links`), each pair with its credit; and what the matcher learns from them and from the sources' own facts (`*.matcher`, `*.kinds`, `*.held-out.tsv`, `pack-sheet.tsv`), only on the `experimental` branch and not in the repository; `chat` doesn't read them |
| Wikidata (solar system subset, practice data for an experiment) | CC0 1.0 (public domain dedication); every fact still credits its item ID and statement ID | `solar-wikidata.hdc` (`peeso-membrane compile-wikidata`), only on the `experimental` branch; `chat` doesn't read it |
| Gazetteer of Planetary Nomenclature (International Astronomical Union, USGS Astrogeology Science Center, NASA; KML files of 2026-12-23) | Public domain: "Use constraints: Public domain." in the metadata packed with 43 of the 52 files used; the other 9 carry no metadata and fall under the USGS policy (read 2026-12-24) that its information is in the public domain; credit asked: "courtesy of the U.S. Geological Survey" | `solar-usgs.hdc` (`peeso-membrane compile-usgs`), as above |
| ConceptNet 5.7 (its WordNet facts come from WordNet 3.1, dataset `/d/wordnet/3.1`) | CC BY-SA 4.0 (some assertions CC BY 4.0); credit per fact | `conceptnet.hdc`, answers, `wonder` |
| WordNet 3.0, Princeton University (NLTK's `corpora/wordnet.zip`; its README and LICENSE both say 3.0, checked 2026-12-22, SHA-256 `cbda5ea6…46ab59`) | WordNet 3.0 licence (SPDX `WordNet`: permissive, keep the notice) | `<image>.senseranks` (`peeso-cli sense-ranks`), `<image>.wordclasses` (`peeso-cli online word-classes`), usage domains in `data/fairness/usage.tsv.gz` and the group list `data/fairness/groups.tsv` (`peeso-cli fairness build-usage`, `fairness groups`), `converse-data --wordnet` (articles, mass nouns, plurals and names in the conversational engine's generated wording) |
| English Wiktionary (pages-articles dump of 2026-12) | CC BY-SA 4.0 (text), by Wiktionary contributors; credit and share-alike | `data/fairness/usage.tsv.gz`: per labelled sense only its labels (slang, derogatory, ...), the sense number and a bag of words; no definitions. The file is a derived work under CC BY-SA 4.0, credited in its header, and answers that use a label name Wiktionary and the sense |
| Open English WordNet 2026 (Open English WordNet team; `english-wordnet-2026.zip` from en-word.net, SHA-256 `8a535117…50fb20`, licence checked on the site and in the files 2026-12-23) | CC BY 4.0; credit. Derived from Princeton WordNet, whose notice is kept below | `data/dictionary/english.dict.gz` (`peeso-cli compile-dictionary`): definitions quoted, changed: examples, labelled senses and relations left out, senses ordered by WordNet 3.0's use counts; credited in every answer that is asked for its source |
| English Wiktionary (articles dump), optional | CC BY-SA 4.0 (text), by Wiktionary contributors; credit and share-alike | `wiktionary.dict` (`peeso-cli compile-dictionary --wiktionary`, `build-base wiktionary`): definitions quoted, markup removed. Built on the user's machine, not part of this repository; its own file under CC BY-SA 4.0 |
| ConceptNet Numberbatch 19.08, English (Speer, Chin and Havasi, "ConceptNet 5.5", AAAI 2017) | CC BY-SA 4.0; credit and share-alike | `<image>.near` (`peeso-cli compile-near`): each word's nearest concepts and how close they are, no vectors. Built on the user's machine, not part of this repository; the file is a derived work under CC BY-SA 4.0. It only proposes words to ask about and states no fact |
| CLINC150 (Larson et al., "An Evaluation Dataset for Intent Classification and Out-of-Scope Prediction", EMNLP 2019; github.com/clinc/oos-eval) | CC BY 3.0; credit | training part: `data/understand/intents.bin` (weights only, no sentence is kept), changed: intents mapped to ours, the rest to "none". Validation and test parts: cut-offs and `scripts/outside_test.py`. The data is kept outside the repository |
| MASSIVE 1.1, English (FitzGerald et al., 2022, Amazon; built on SLURP by Bastianelli et al., 2020, also CC BY 4.0) | CC BY 4.0; credit | as CLINC150 |
| W3C RDF, RDFS and OWL vocabularies (`lod_bootstrap/rdf`) | W3C Document/Software licence; recorded as "unknown" in the image's `.source` because the LOD catalog names none | `lod_base.hdc` |
| dsojevic/profanity-list, `en.json` (SHA-256 `bcf8bfc0…9c502c`, read 2026-12-22) | MIT, Copyright (c) 2021 David Sojevic (LICENSE checked at the source; it doesn't say where its words come from) | `scripts/build_slur_hashes.py`: a second opinion on words a dictionary already labels, and their spellings; never a source on its own. Only hashes are kept |
| GeoNames places (as packaged in geonamescache 3.0.2 from PyPI, itself MIT) | CC BY 4.0, https://www.geonames.org; credit | `scripts/build_slur_hashes.py` (hashes of place names that contain a listed word) and `scripts/safety_net_test.py`; the files are kept outside the repository |
| Wikidata given names and animal breeds | CC0 1.0 | `scripts/build_slur_hashes.py`: ordinary names are kept off the list |
| Project Gutenberg books | public domain in the USA; text is never stored | `wonder` |
| English Wikipedia pages (online facts and the 30 saved test pages) | CC BY-SA 4.0 (text); facts extracted from them are credited with page title, URL and date | `online.hdc`; the saved test pages are kept outside the repository (`/mnt/project-files/knowledge-online/pages/`) and are never committed |
| ArchWiki pages (online facts and saved test pages) | GNU FDL 1.3 or later | as above |
| Backblaze Drive Stats (hard drive test data), 2023 Q1–Q4, 4 drive models | Backblaze's terms: cite Backblaze as the source; you are solely responsible for how you use the data; you may sell derivative works based on the data, but you may not sell the data itself (no named licence) | `watch` (`peeso-cli watch slice` / `watch run`): `watch.hdc` holds only counted facts, credited to the dataset; the zips and the slice are kept outside the repository and are never committed or shipped |
| Simple English Wikipedia (articles dump, lead sentences) | CC BY-SA 4.0 (text) | `converse-data`: lead sentences whose extracted fact covers the whole sentence become conversational-engine training pairs, each credited with its article title and URL; the pairs are kept outside the repository and never committed; the model trained on them is credited below |
| English Wiktionary (articles dump, noun headers only) | CC BY-SA 4.0 | `examples/countability.rs` reads the `enwiktionary-latest-pages-articles.xml.bz2` dump (2026-12-22) once and keeps, per lower-case word, only its countability class (counted, uncountable, both, plural only) and whether its first English part of speech is an adjective or a verb; no definitions or text are kept; the uncounted words go with the model as `countability.tsv` (facts about words, kept outside the repository) |
| ConceptNet 5.7 surface text | as ConceptNet above (per assertion CC BY 4.0 or CC BY-SA 4.0) | `converse-data`: one-fact training pairs and the article table (how each concept is written: "a dog", bare "water") |
| OpenAssistant Conversations, oasst1 (2023-04-12 ready export) | Apache-2.0 (dataset card `license: apache-2.0`, LICENSE file checked 2026-12-20; no NOTICE file) | `data/converse/handwritten.tsv`: short lines the repo admin chose, each credited; `converse-data --oasst`: short assistant replies to greetings, thanks and goodbyes, filtered; kept outside the repository |
| MultiWOZ 2.2 (Budzianowski et al., EMNLP 2018; Zang et al., 2020; read at github.com/budzianowski/multiwoz) | CC BY 4.0 (University of Cambridge repository, item 1810/294507); the GitHub repository says MIT; credit | `scripts/reply_candidates.py`: short lines as candidates for hand-written replies. The ones the repo admin chose are in `data/converse/handwritten.tsv`, each credited |
| Taskmaster-1 and -2 (Byrne et al., Google, 2019 and 2020) | CC BY 4.0; credit | as MultiWOZ |
| Schema-Guided Dialogue (Rastogi et al., Google, 2020) | CC BY-SA 4.0; credit and share-alike | as MultiWOZ; no line found only here is used |
| everyday-conversations-llama3.1-2k (Hugging Face) | Apache-2.0; written by Llama-3.1-70B-Instruct, so the Llama 3.1 Community License may bear on its text (read 2026-12-23: a distributed AI model trained or improved with Llama output must have a name starting with "Llama") | as MultiWOZ; lines found only here are left out |
| HelpSteer2 (NVIDIA, 2024) | CC BY 4.0; credit | `scripts/reply_rank.py`: the human helpfulness ratings, kept as ten weights; no reply text |
| Dolly 15k (Databricks, 2023) | CC BY-SA 3.0; credit and share-alike | `scripts/question_pool.py`: questions only, as understanding tests; kept outside the repository, never trained on |
| UltraChat (Ding et al., Tsinghua University, 2023) | MIT; its project page adds "research and educational purposes"; written with OpenAI's ChatGPT Turbo, whose terms (read 2026-12-23) forbid using output to build models that compete with OpenAI | as Dolly: about 5,000 opening questions of the user side, tests only; its assistant replies are never read |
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

**The safety net's list** (`data/fairness/blocked.sha256.tsv`) is a derived work of Wiktionary under
CC BY-SA 4.0 (labels by Wiktionary contributors, https://en.wiktionary.org), with WordNet 3.0 labels
(notice above), GeoNames (CC BY 4.0) and Wikidata (CC0).

**dsojevic/profanity-list** — "MIT License. Copyright (c) 2021 David Sojevic. Permission is hereby
granted, free of charge, to any person obtaining a copy of this software and associated
documentation files (the "Software"), to deal in the Software without restriction, including
without limitation the rights to use, copy, modify, merge, publish, distribute, sublicense, and/or
sell copies of the Software, and to permit persons to whom the Software is furnished to do so,
subject to the following conditions: The above copyright notice and this permission notice shall be
included in all copies or substantial portions of the Software. THE SOFTWARE IS PROVIDED "AS IS",
WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF
MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS
OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF
CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR
OTHER DEALINGS IN THE SOFTWARE."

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
| httparse | 1.10 | MIT OR Apache-2.0 | `api`: reads the head of HTTP requests (already in the tree through ureq) |
| getrandom | 0.4 | MIT OR Apache-2.0 | `content`: random API keys (already in the tree) |
| legible | =0.5.1 (pinned) | Apache-2.0 (checked in its Cargo.toml and LICENSE; no NOTICE file) | `online`: Readability fallback (`online::extract::Legible`), used when trafilatura-rust finds under 500 characters |
| trafilatura-rust | =0.2.0 (pinned) | Apache-2.0 (checked in its Cargo.toml and LICENSE) | `online`: main-text and metadata extraction, behind `online::extract::MainText` |
| serde_json | 1 | MIT OR Apache-2.0 | `watch`: reads `smartctl -j` output in `peeso-cli watch drives` (already in the tree through legible); `peeso-converse`: frames and pairs as JSON |
| serde (derive) | 1 | MIT OR Apache-2.0 | `peeso-converse`: the meaning frame (already in the tree through legible) |
| csv | 1.4 | Unlicense OR MIT | `wonder` catalog |
| bzip2 | 0.6 | MIT OR Apache-2.0 | `wonder` (Gutenberg RDF dump), `fairness` (Wiktionary dump) |
| tar | 0.4 | MIT OR Apache-2.0 | `wonder` (Gutenberg RDF dump) |
| candle-core, candle-nn | =0.11.1 (pinned), default features off | MIT OR Apache-2.0 | `peeso-converse`: the conversational engine network (CPU only). Their tree adds gemm and pulp (MIT), safetensors and tokenizers (Apache-2.0; tokenizers comes with candle-core and is not used), rayon, half, rand (MIT OR Apache-2.0); esaxx-rs without its C++ part |
| libc | 0.2 | MIT OR Apache-2.0 | `storage-mmap` and `snn-kernel` (mmap, mlock) |
| flate2 | 1.1 | MIT OR Apache-2.0 | `peeso-cli` (ConceptNet `.csv.gz`), `wonder`, `fairness` (`usage.tsv.gz`), `peeso-converse` (`converse-data`: the ConceptNet dump and oasst1) |
| sha2 | 0.11 | MIT OR Apache-2.0 | `fairness`: hashes a reply's words for the output safety net |
| libc | 0.2 | MIT OR Apache-2.0 | `storage-mmap` and `snn-kernel` (mmap, mlock), `understand` (local time) |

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

## Duckling (rules for numbers, durations, units, dates and times)

The crate `understand` follows the English rules of [Duckling](https://github.com/facebook/duckling)
(commit 59a13ff87b1aa8be6b93d387244f8636b26185c5), rewritten as plain Rust; no Duckling code is run.
Its English example lists are read from a checkout by `scripts/extract_test.py` and are not part of
this repository. BSD 3-Clause licence, kept as required:

> BSD License
>
> For Duckling software
>
> Copyright (c) 2016-present, Facebook, Inc. All rights reserved.
>
> Redistribution and use in source and binary forms, with or without modification,
> are permitted provided that the following conditions are met:
>
>  * Redistributions of source code must retain the above copyright notice, this
>    list of conditions and the following disclaimer.
>
>  * Redistributions in binary form must reproduce the above copyright notice,
>    this list of conditions and the following disclaimer in the documentation
>    and/or other materials provided with the distribution.
>
>  * Neither the name Facebook nor the names of its contributors may be used to
>    endorse or promote products derived from this software without specific
>    prior written permission.
>
> THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS" AND
> ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE IMPLIED
> WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
> DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT HOLDER OR CONTRIBUTORS BE LIABLE FOR
> ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES
> (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES;
> LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND ON
> ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
> (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF THIS
> SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.

## Rasa Open Source (ideas and test material)

[Rasa Open Source](https://github.com/RasaHQ/rasa) (Apache-2.0, commit
60a3cff9c08183760355b07bd60f5223d8916d6b). No code or data of it is part of this repository.
`scripts/understand_test.py` reads example messages from a checkout: the greeting, goodbye, thanks,
mood and "are you a bot" examples of its moodbot and formbot, and the messages to its own help bot in
`data/test_nlu_no_responses/sara_nlu_data.yml`. Nothing is trained
on them. The conversation tests in `tests/stories/` borrow the idea of its test stories, in a format of
our own.

## Holiday dates (checks only)

The holiday rules in `data/understand/holidays.tsv` and `crates/understand/src/moon.rs` were written for this
project; new moons follow the published formulas of Jean Meeus, *Astronomical Algorithms*. They were compared
with the Python packages [holidays](https://github.com/vacanza/holidays) 0.111 (MIT),
[lunardate](https://pypi.org/project/lunardate/) 0.3.1 (GPL-3.0-or-later) and [pyluach](https://pypi.org/project/pyluach/) 2.3.0 (MIT) by
`scripts/holiday_check.py` and by hand. No code or data of theirs is part of this repository.
