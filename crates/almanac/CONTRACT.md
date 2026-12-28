# `almanac` Crate Contract

Dates, places, counts and makers of well-known people, places, organisations and works, by name.

## Inputs
- An almanac file made by `peeso-cli compile-wikidata --wide`, mapped read-only.

## Outputs
- `Almanac::find`: every item with exactly this name or other name (capitals, accents, punctuation and a
  leading "the" don't count) and how well known it is, best first. Nothing when there is none.
- `Item`: its facts, each with the statement it came from. `when`: dates in words, as exact as known.
- A fact can be marked as over (`was`), with everyone else who founded it (`with`), with the label a page's box gives a date (`label`, "Incorporated") and with the sort of thing it is about;
  `Sort` gives the verb that fits (founded, created, made, emerged).
- `Never`: the "never say" list, by item ID, property ID or name.

## Rules
- Never guesses at a similar name, and never fills in a missing fact.
- Never tells a Wikidata fact of a property in `untold` (dates of beginning, deaths, founders, births,
  birthplaces and authors), nor a capital that no longer is,, even from an older file that holds it: checked against Wikipedia, too many were wrong.
  The same facts read on a page, whose source is the page's address, are told. `Item::of` gives only what is
  told; `Item::known` gives every fact, for checks that say nothing of it (whether someone has died).
- No network access, no neural network; nothing is loaded into memory when a file is opened.
