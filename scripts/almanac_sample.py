#!/usr/bin/env python3
"""Draw random facts of an almanac for a person to read (dataset checklist: 50 lines, by seed).

    almanac_sample.py world.almanac --seed 20270303 [--count 50]

Every property gets the same share, so rare ones are read too."""
import argparse
import collections
import random

SAYS = {
    "born": "was born", "died": "died", "born_in": "was born in",  "author": "was written by", "wrote": "wrote", "capital": "has as its capital", "capital_of": "is the capital of", "people": "had", "in": "is in",
}


def says(prop, sort, notes):
    """The words between the item and the value, as an answer would have them."""
    was = "was" in notes
    if prop == "founded":
        return "emerged" if sort == "emerged" else f"was {sort}"
    if prop in ("founder", "started"):
        thing = next((n[3:] for n in notes if n.startswith("as ")), "founded") if prop == "started" else sort
        verb = "founded" if thing in ("founded", "formed", "established", "built") else thing.replace("emerged", "started")
        verb = "co-founded" if "shared" in notes and verb == "founded" else verb
        return verb if prop == "started" else f"was {verb} by"
    if prop == "author" and sort not in ("founded", "written", "established"):
        return f"was {sort} by"
    return SAYS[prop].replace("is ", "was ").replace("has ", "had ") if was else SAYS[prop]


p = argparse.ArgumentParser()
p.add_argument("almanac")
p.add_argument("--seed", required=True)
p.add_argument("--count", type=int, default=50)
a = p.parse_args()
facts = collections.defaultdict(list)
with open(a.almanac, encoding="utf-8") as f:
    for line in f:
        cells = line.rstrip("\n").split("\t")
        if len(cells) > 7 and cells[1] == "=":
            for cell in cells[7:]:
                prop, value, source, *notes = cell.split("|")
                facts[prop].append((cells[4], says(prop, cells[6], notes), value, cells[2], source))
draw = random.Random(a.seed)
picked = [fact for n, prop in enumerate(sorted(facts)) for fact in draw.sample(facts[prop], a.count // len(facts) + (n < a.count % len(facts)))]
for i, (name, says, value, item, source) in enumerate(picked, 1):
    if says == "had":
        count, _, year = value.partition(";")
        value = f"{int(count):,} people" + (f" in {year}" if year else "")
    print(f"{i}. **{name}** {says} {value} ([{item}](https://www.wikidata.org/wiki/{item}), {source.split()[0]})")
