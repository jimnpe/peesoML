#!/usr/bin/env python3
"""Draw random definitions for a person to read (dataset checklist: 50 lines, by seed).

    dictionary_sample.py data/dictionary/english.dict.gz --seed 20270202 [--count 50]"""
import argparse
import gzip
import random

p = argparse.ArgumentParser()
p.add_argument("dictionary")
p.add_argument("--seed", required=True)
p.add_argument("--count", type=int, default=50)
a = p.parse_args()
with (gzip.open if a.dictionary.endswith(".gz") else open)(a.dictionary, "rt", encoding="utf-8") as f:
    senses = [line.rstrip("\n").split("\t") for line in f if not line.startswith("#") and "\tname\t" not in line]
for i, (word, pos, _, definition) in enumerate(sorted(random.Random(a.seed).sample(senses, a.count)), 1):
    print(f"{i}. **{word}** ({pos}): {definition}")
