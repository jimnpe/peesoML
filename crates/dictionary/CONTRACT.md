# `dictionary` Crate Contract

What words mean, from openly licensed dictionaries, each in its own file.

## Inputs
- Building: the WordNet database files of Open English WordNet (CC BY 4.0) or Princeton WordNet 3.0, or
  the English Wiktionary articles dump (CC BY-SA 4.0), and `data/fairness/usage-labels.tsv`.
- Answering: a dictionary file made by `peeso-cli compile-dictionary`, mapped read-only.

## Outputs
- `Dictionary::senses`: a word's senses in the dictionary's order, written with its capitals (`name` rows say a word is also a name the dictionary doesn't define), or those of the word it is a regular
  form of. Nothing when the word isn't there; no guess at a similar word.
- `Dictionary::credit`: name and licence, said with every answer that asks for its source.

## Rules
- Definitions are quoted as written, shortened only at a whole part. Wiktionary markup that isn't
  understood drops the definition.
- Senses labelled slang, derogatory, slur, offensive or vulgar are never written to the file. Names of
  people and places are not taken from Wiktionary.
- One source per file, so a share-alike dictionary never mixes with another, and either can be deleted.
- No network access, no neural network; nothing is loaded into memory when a file is opened.
