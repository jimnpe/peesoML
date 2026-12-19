# Third-party notices

Every outside crate, service and dataset peesoML uses, with its licence and where it is used.
peesoML itself is AGPL-3.0 (see LICENSE). Notices each licence requires are kept below.

## Services

| Name | Terms | Where it is used |
|---|---|---|
| Wikidata Query Service (query.wikidata.org) | Wikimedia Terms of Use and the WDQS User-Agent and rate-limit policy | `peeso-cli wikidata-fetch` only: bounded SPARQL queries, one every 5 s, with a clear User-Agent; answers cached locally so builds run offline |
| Project Gutenberg official mirrors (gutenberg.pglaf.org) and offline catalog | Project Gutenberg terms; no crawling | `wonder fetch` |
| Amazon S3 (ConceptNet downloads) | download only | fetching the ConceptNet 5.7 dump for `compile-conceptnet` |

## Datasets

| Name | Licence | Where it is used |
|---|---|---|
| Wikidata (IT and computing subset) | CC0 1.0 (public domain dedication); no notice required, every fact still credits its item ID and statement ID | `wikidata.hdc` (`compile-wikidata`), answers |
| ConceptNet 5.7 | CC BY-SA 4.0 (some assertions CC BY 4.0); credit per fact | `conceptnet.hdc`, answers, `wonder` |
| WordNet 3.0 (as packaged by NLTK) | WordNet 3.0 licence | `<image>.senseranks` (`peeso-cli sense-ranks`) |
| W3C RDF, RDFS and OWL vocabularies (`lod_bootstrap/rdf`) | W3C Document/Software licence; recorded as "unknown" in the image's `.source` because the LOD catalog names none | `lod_base.hdc` |
| Project Gutenberg books | public domain in the USA; text is never stored | `wonder` |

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

**Wikidata** — CC0 1.0 Universal: no attribution is required. peesoML credits it anyway
("Wikidata (CC0 1.0) [Q… P… statement Q…$…]").

## Rust crates (direct dependencies)

| Crate | Version | Licence | Where it is used |
|---|---|---|---|
| ureq | 3.6 | MIT OR Apache-2.0 | HTTPS client: `wonder` fetch, `wikidata` fetch |
| csv | 1.4 | Unlicense OR MIT | `wonder` catalog |
| bzip2 | 0.6 | MIT OR Apache-2.0 | `wonder` (Gutenberg RDF dump) |
| tar | 0.4 | MIT OR Apache-2.0 | `wonder` (Gutenberg RDF dump) |
| flate2 | 1.1 | MIT OR Apache-2.0 | `peeso-cli` (ConceptNet `.csv.gz`), `wonder` |
| libc | 0.2 | MIT OR Apache-2.0 | `storage-mmap` and `snn-kernel` (mmap, mlock) |

Transitive crates are listed with their licences in `Cargo.lock`'s registry metadata; all
come under the MIT, Apache-2.0, ISC, BSD or Unicode licences chosen by their authors.
