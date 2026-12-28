# `wikidata` Crate Contract

Imports an IT and computing subset of Wikidata (hardware, networking, software, protocols, file
systems, operating systems, storage) into a removable `wikidata.hdc` image.

## Inputs
- `data/wikidata/roots.tsv`: root classes (QID, the English label it must have, include or
  exclude, minimum sitelinks for instances).
- The Wikidata Query Service, for `fetch` only: bounded queries (root check; members `LIMIT
  20000` per root; statements and labels for fixed batches of 200 items).
- The cache directory (`wikidata_cache/`): every answer as returned (TSV), `items.txt` and
  `manifest.tsv` (file, date fetched, rows, endpoint).

## Outputs
- `wikidata.hdc` (read-only base image): one node per item (English label) and per English
  alias; edges P31/P279 → IsA, P361 → PartOf, P366 → UsedFor, P828 (has cause) → cause Causes
  item, P1542 (has effect) → item Causes effect, alias ↔ item Synonym; weight 2.0.
- `wikidata.hdc.sitelinks`: node id, QID and English Wikipedia title of each item that has one
  (used by search to look a sense up by its own title).
- `wikidata.hdc.names`, `.source` (Wikidata, CC0 1.0, dates fetched), `.edgecredits` (per edge:
  item ID, property and statement ID, or the alias it came from).

- `wide`, `wide_build`: the wide import. Queries by number of language links (30 and up), cached in
  `wide-v1/`, `wide-names-v1/`, `wide-ends-v1/` and `wide-around-v1/` (the areas around small places), compiled into an almanac file (see the `almanac`
  crate) without anything on the "never say" list. Of living people only the year of birth; a death
  once it is six weeks old; nothing on anyone under 18; no sensitive property is asked for.
- `<almanac>.held.tsv`: founders held back (founding members, not alive then, a rival with a source, an institution made
  by law, a list of founders with someone unnamed).

## Forbidden Operations
- **No network outside `fetch`**; `compile` reads only the cache.
- **A cached answer that can't be read is an error**, never a reason to ask again.
- **Never send a query already in the cache**, never more than one query every 5 seconds,
  never without the User-Agent, never anything personal (a contact is added only with `--contact`).
- **Never write any other image**; deleting `wikidata.hdc*` removes the source cleanly.
- **Never take half an answer**: one the service cut off is asked for again, with longer waits, and a
  fetch that gives up says so and keeps what it has.
- No full-dump download, no neural networks, no LLMs.
