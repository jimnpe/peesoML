# `peeso-membrane` Crate Contract

The membrane: an experiment on the `experimental` branch, off by default. It sits between
peesoML's own sources, matches the same thing across them and proposes links nobody wrote down.
The network proposes, the data decides. Built in gated phases; so far Phase 1a, the links the
sources already state, and Phase 1b, a matcher learned from them.

## Inputs
- peesoML's own sources, read-only: the names of the ConceptNet image, the dictionary (`english.dict`
  and the Open English WordNet file it is built from), Wikidata (the IT import's cached names and
  the almanac), the IT pack and the drive facts table.
- The links between them: ConceptNet's `ExternalURL` lines, and Wikidata's WordNet 3.1 synset IDs
  (P8814) and interlingual index IDs (P5063).
- For the matcher: ConceptNet's facts around its linked words (`conceptnet-near`), the
  dictionary's definitions and relations, the almanac's kinds and facts and the IT import's
  statements. Items Wikidata has merged since are followed (`fetch-merged`).
- Practice only, a small solar system graph: `data/membrane/solar-roots.tsv` through the
  `wikidata` crate's client, and the USGS Gazetteer of Planetary Nomenclature's KML files listed in
  `data/membrane/usgs-bodies.tsv`. Nothing is added to it. `operator-starts.tsv` only feeds the
  sample's operator warning.

## Outputs
- `own-links`: a report, and one `<a>-to-<b>.pairs.tsv` per two linked sources: half (practice or
  held out, by seed), class (easy, shared name, different names), both IDs and names, credit.
  These files are the answer key for matching.
- `match`: a split into train, dev and held-out by groups of joined IDs, so nothing crosses it;
  one `.matcher` file per two sources (a weight per feature and the cut-off, plain text), with and
  without what came from WordNet; a report on dev.
- `match-final`: the held-out half's score, once, and every decision with its confidence, how much
  names, other names, definition, neighbours, kind and fame pushed it, and why a wrong one went
  wrong. `conflicts.tsv`: years two matched entries disagree on, side by side with both credits.
- `pack-sheet`: what other sources have under the IT pack's names, for a person to mark; the
  matcher's answers go to a separate file.
- `match-fresh`: whether answering only with a shared name or other name helps, on entries
  peesoML never had (`fetch-fresh`), scored once; and a second look with the halves changed over.
- `link`: all links between the sources, one `.links.tsv` per two, each tagged `stated` (with its
  credit) or `inferred` (with what inferred it, its confidence and why). ConceptNet to Wikidata and
  Wikidata to the dictionary use the matcher as the repo admin's exception: it didn't pass its gate.
  ConceptNet to the dictionary uses names alone. How often inferred links of entries without any
  stated link are right was never measured.
- The practice graph's images `solar-wikidata.hdc` and `solar-usgs.hdc`, each with
  - `.names` (id, name, label as written) and `.source` (dataset, licence, dates);
  - `.relations`: the exact relation of each edge. The image itself uses the relations it has;
  - `.edgecredits`: the statement or page behind each edge;
  - `.numbers`: node, measure, value, unit, credit. Different figures are all kept, never averaged;
  - `.key`: IDs in other catalogues, the answer key.
- `--sample`: facts drawn by seed. Things that share a name are told apart, a plain number has no
  unit, and an operator founded after the event is flagged.

## Forbidden Operations
- **The matcher never reads an answer key**: no `.pairs.tsv`, `.key`, external link or gazetteer page
  address. `match-final` refuses a second run on the same output folder. The features never use the
  key; which kinds go together is counted on the train part only.
- **The headline is the score without WordNet**: no facts of its dataset, and neither the part of
  speech nor the category in a WordNet sense's URI.
- No transformer and no large network: the matcher is linear.
- **Personal memories are never read** by any command here. Tests use made-up ones only.
- **No network outside `fetch`, `fetch-keys`, `fetch-merged` and `fetch-fresh`** (one query every 5 seconds, cached; every property
  is checked against its English label first). Nothing personal is sent.
- **Never write another crate's image**, and nothing else reads these files: `chat` doesn't load them.
- Never guess: a number in a unit not listed in `props.rs` is dropped and counted; a link whose
  end isn't in peesoML is counted, not repaired.
- No HDC crate depends on this one.
