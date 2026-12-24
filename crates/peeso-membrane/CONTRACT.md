# `peeso-membrane` Crate Contract

The membrane: an experiment on the `experimental` branch, off by default. It sits between
peesoML's own sources, matches the same thing across them and proposes links nobody wrote down.
The network proposes, the data decides. Built in gated phases; so far only Phase 1, the links the
sources already state (no network).

## Inputs
- peesoML's own sources, read-only: the names of the ConceptNet image, the dictionary (`english.dict`
  and the Open English WordNet file it is built from), Wikidata (the IT import's cached names and
  the almanac), the IT pack and the drive facts table.
- The links between them: ConceptNet's `ExternalURL` lines, and Wikidata's WordNet 3.1 synset IDs
  (P8814) and interlingual index IDs (P5063).
- Practice only, a small solar system graph: `data/membrane/solar-roots.tsv` through the
  `wikidata` crate's client, and the USGS Gazetteer of Planetary Nomenclature's KML files listed in
  `data/membrane/usgs-bodies.tsv`. Nothing is added to it. `operator-starts.tsv` only feeds the
  sample's operator warning.

## Outputs
- `own-links`: a report, and one `<a>-to-<b>.pairs.tsv` per two linked sources: half (practice or
  held out, by seed), class (easy, shared name, different names), both IDs and names, credit.
  These files are the answer key for matching.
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
  address. The held-out half is scored once.
- **Personal memories are never read** by any command here. Tests use made-up ones only.
- **No network outside `fetch` and `fetch-keys`** (one query every 5 seconds, cached; every property
  is checked against its English label first). Nothing personal is sent.
- **Never write another crate's image**, and nothing else reads these files: `chat` doesn't load them.
- Never guess: a number in a unit not listed in `props.rs` is dropped and counted; a link whose
  end isn't in peesoML is counted, not repaired.
- No HDC crate depends on this one.
