#!/usr/bin/env python3
"""Draws seeded "is X Y?" property questions from the conversational engine's held-out
HasProperty frames (subjects never seen in training) for data/answer_dev.tsv. Each line is
written with expected `?`: the dev list skips it until a person labels it yes or no, and then
it counts towards the strong-fact cut-off (answer::dev::strong_cutoff).

    scripts/draw_property_dev.py HELDOUT.jsonl [--n 40] [--seed 20261222] >> data/answer_dev.tsv
"""
import argparse
import json
import random

ap = argparse.ArgumentParser()
ap.add_argument("heldout")
ap.add_argument("--n", type=int, default=40)
ap.add_argument("--seed", type=int, default=20261222)
a = ap.parse_args()

facts = set()
with open(a.heldout, encoding="utf-8") as fh:
    for line in fh:
        f = json.loads(line)["frame"]
        if f.get("relation") != "HasProperty" or f.get("question") != "what_is" or not f.get("subject"):
            continue
        for o in f.get("objects", []):
            facts.add((f["subject"]["name"], o["name"]))
facts = sorted(facts)
random.Random(a.seed).shuffle(facts)
print(f"# Drawn {min(a.n, len(facts))} of {len(facts)} held-out property facts (seed {a.seed}); `?` until labelled.")
def verb(name):
    w = name.split()[-1]
    return "are" if w.endswith("s") and not w.endswith(("ss", "us", "is")) else "is"


for s, y in facts[: a.n]:
    print(f"graph\t{verb(s)} {s} {y}?\t?")
