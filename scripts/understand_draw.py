#!/usr/bin/env python3
"""Draws the concepts of the understanding tests from the ConceptNet dump with a seed.

    understand_draw.py <conceptnet-assertions-5.7.0.csv.gz> <seed> <per kind> > concepts.tsv

One line per draw: kind, x, y ("-" when the kind has one concept). Only English one-word
concepts of facts with weight 2 or more, so the plain question has something to answer."""
import gzip
import json
import random
import sys

RELATIONS = {
    "/r/IsA": ["what"], "/r/UsedFor": ["used"], "/r/AtLocation": ["where"], "/r/Causes": ["effects", "causes"],
    "/r/Antonym": ["opposite"], "/r/HasProperty": ["property"], "/r/HasPrerequisite": ["whatif"],
}


def word(uri):
    part = uri.split("/")
    return part[3] if len(part) > 3 and part[2] == "en" and part[3].isalpha() and len(part[3]) > 2 else None


def main():
    dump, seed, per = sys.argv[1], int(sys.argv[2]), int(sys.argv[3])
    pool = {k: set() for kinds in RELATIONS.values() for k in kinds}
    kinds_of = {}
    with gzip.open(dump, "rt", encoding="utf-8") as f:
        for line in f:
            _, rel, start, end, info = line.rstrip("\n").split("\t")
            if rel not in RELATIONS or not start.startswith("/c/en/") or not end.startswith("/c/en/"):
                continue
            a, b = word(start), word(end)
            if json.loads(info)["weight"] < 2:
                continue
            for kind in RELATIONS[rel]:
                if kind == "property" and a and b:
                    pool[kind].add((a, b))
                elif kind in ("causes", "whatif") and b:
                    pool[kind].add((b, "-"))
                elif kind not in ("property", "causes", "whatif") and a:
                    pool[kind].add((a, "-"))
            if rel == "/r/IsA" and a and b:
                kinds_of.setdefault(b, set()).add(a)
    pool["common"] = {(m[0], m[1]) for v in kinds_of.values() if len(v) > 1 for m in [sorted(v)[i:i + 2] for i in range(0, len(v) - 1, 2)]}
    rng = random.Random(seed)
    print("# seed", seed)
    for kind in sorted(pool):
        items = sorted(pool[kind])
        for x, y in rng.sample(items, min(per, len(items))):
            print(kind, x, y, sep="\t")


main()
