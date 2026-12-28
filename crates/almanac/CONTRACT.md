# `almanac` Crate Contract

Dates, places, counts and makers of well-known people, places, organisations and works, by name.

## Inputs
- An almanac file made by `peeso-cli compile-wikidata --wide`, mapped read-only.

## Outputs
- `Almanac::find`: every item with exactly this name or other name (capitals, accents, punctuation and a
  leading "the" don't count) and how well known it is, best first. Nothing when there is none.
- `Item`: its facts, each with the statement it came from. `when`: dates in words, as exact as known.
- A fact can be marked as over (`was`), with everyone else who founded it (`with`) and with the sort of thing it is about;
  `Sort` gives the verb that fits (founded, created, made, emerged).
- `Never`: the "never say" list, by item ID, property ID or name.

## Rules
- Never guesses at a similar name, and never fills in a missing fact.
- Never tells when something founded, formed or established began (`Sort::is_founding`), even from an older file
  that holds the date: about a quarter of Wikidata's founding dates were wrong when checked. Other dates of
  beginning (built, made, painted, written, created) are told only of a known kind of thing that couldn't be an
  organisation, a place or a group (`Sort::date_is_told`).
- No network access, no neural network; nothing is loaded into memory when a file is opened.
