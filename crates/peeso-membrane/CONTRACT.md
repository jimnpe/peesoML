# `peeso-membrane` Crate Contract

The membrane: an experiment on the `experimental` branch, off by default. It matches the same
thing across sources and proposes links nobody wrote down. The network proposes, the data
decides. Built in gated phases on the solar system; so far only Phase 1, the graph (no network).

## Inputs
- `data/membrane/solar-roots.tsv` and the Wikidata Query Service through the `wikidata` crate's
  client (`fetch` only: bounded queries, one every 5 seconds, cached). Every class and property
  is checked against its English label first.
- The USGS Gazetteer of Planetary Nomenclature's KML files, one per body listed in
  `data/membrane/usgs-bodies.tsv`.

## Outputs
- One read-only image per source: `solar-wikidata.hdc`, `solar-usgs.hdc`, each with
  - `.names` (id, name, label as written) and `.source` (dataset, licence, dates);
  - `.relations`: the exact relation of each edge ("Orbits", "OnBody", "NamedAfter" …). The image
    itself uses the relations it has: `Orbits` and the like are `RelatedTo`, `OnBody` is
    `AtLocation`;
  - `.edgecredits`: the statement or page behind each edge;
  - `.numbers`: node, measure, value, unit, credit. Different figures are all kept, never averaged;
  - `.key`: IDs in other catalogues, the answer key for matching.

## Forbidden Operations
- **The matcher never reads `.key`**, nor a gazetteer page address, which holds the same ID.
- **No network outside `fetch`.** Nothing personal is sent.
- **Never write another image**, and nothing else reads these ones: `chat` doesn't load them.
- Never guess: a number in a unit not listed in `props.rs` is dropped and counted.
- No HDC crate depends on this one.
