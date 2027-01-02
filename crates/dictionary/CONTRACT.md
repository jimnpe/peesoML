# `dictionary` Crate Contract

What words mean, from openly licensed dictionaries, each in its own file.

## Inputs
- Building: the WordNet database files of Open English WordNet (CC BY 4.0) or Princeton WordNet 3.0, or
  the English Wiktionary articles dump (CC BY-SA 4.0), and `data/fairness/usage-labels.tsv`.
- Building: Wikipedia's list of computing and IT abbreviations (CC BY-SA 4.0) as wikitext (`list::read`): each
  "* [[Page|ABC]]—long name" line whose label is written as an abbreviation becomes a computing sense. The
  result ships as `data/dictionary/computing.dict`, with the page's revision in its header.
- Answering: a dictionary file made by `peeso-cli compile-dictionary`, mapped read-only.

## Outputs
- `Dictionary::senses`: a word's senses in the dictionary's order, written with its capitals (`name` rows say a word is also a name the dictionary doesn't define), or those of the word it is a regular
  form of. Nothing when the word isn't there; no guess at a similar word.
- `Dictionary::shorts`: the senses of an abbreviation or technical name, which `senses` and `exact` leave
  out. Their part of speech is `abbr`, or `tech` when the labels or an "initialism of" line say computing
  (never for texting or slang), and they keep their capitals ("DHCP", "IPv6").
- `Dictionary::credit`: name and licence, said with every answer that asks for its source.

## Rules
- Definitions are quoted as written, shortened only at a whole part. Wiktionary markup that isn't
  understood drops the definition.
- A Wiktionary sense labelled with a sexual subject (`data/content/adult-subjects.txt`) is kept and marked
  in the header (`# adult<TAB>word<TAB>definition`). `Dictionary::says_adult` finds a reply that gives
  one, and chat withholds it where adult-factual content is off. Sexual orientation and gender identity
  are not adult subjects. A sense with a two-sign word (`adult-two-sign.txt`) is marked too when it links
  to a term with a labelled sense about that word. No other sense the source files under no subject is
  marked. WordNet has no such labels, so its definitions are read by the word lists alone.
- Senses labelled slang, derogatory, slur, offensive or vulgar are never written to the file. Names of
  people and places are not taken from Wiktionary.
- Of Wiktionary's proper nouns only abbreviations and technical names are read: written in capitals or
  with digits, or a definition that says "initialism of" and the like; and the long name one stands for,
  when it has its own entry. One that stands for a place or a person's name is left out, and so is one
  spelled like a word that has no entry in the file ("who").
- An abbreviation for pornography or for the abuse of children is never read, so it is never listed.
- A Wiktionary file says its format in a comment line, so that one made by an older version can be told
  apart and built again.
- One source per file, so a share-alike dictionary never mixes with another, and either can be deleted.
- No network access, no neural network; nothing is loaded into memory when a file is opened.
- A Wiktionary abbreviation counts as computing by its labels (also cryptography, artificial intelligence, machine learning, cybersecurity and information technology or science) or by words of computing in its entry.
