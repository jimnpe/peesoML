#!/usr/bin/env python3
"""Draw random facts of an almanac for a person to read (dataset checklist: 50 lines, by seed).

    almanac_sample.py world.almanac --seed 20270303 [--count 50]

Every property gets the same share, so rare ones are read too."""
import argparse
import collections
import random

SAYS = {
    "born": "was born", "died": "died", "born_in": "was born in",  "author": "was written by", "wrote": "wrote", "capital_of": "is the capital of", "people": "had", "in": "is in",
}


def listed(names):
    return " and ".join(filter(None, [", ".join(names[:-1]), names[-1]]))


def says(prop, sort, notes, several):
    """The words between the item and the value, as an answer would have them."""
    was = "was" in notes
    attributed = sort == "attributed" or "as attributed" in notes
    if prop in ("author", "wrote") and attributed:
        return "is traditionally attributed to" if prop == "author" else "is traditionally credited with"
    if prop == "capital":
        return prop
    if prop == "born_in":
        return "was born"
    if prop == "in":
        return "was" if was else "is"
    if prop == "founded":
        return "emerged" if sort == "emerged" else f"was {sort}"
    if prop in ("founder", "started"):
        thing = next((n[3:] for n in notes if n.startswith("as ")), "founded") if prop == "started" else sort
        verb = "founded" if thing in ("founded", "formed", "established", "built") else thing.replace("emerged", "started")
        verb = "co-founded" if several and verb == "founded" else verb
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
                # "Co-founded" names everyone: all the founders, or whom it was done with.
                others = next((n[5:].split("; ") for n in notes if n.startswith("with ")), [])
                founders = [c.split("|")[1] for c in cells[7:] if c.startswith("founder|")] if prop == "founder" else []
                verb = says(prop, cells[6], notes, others or len(founders) > 1)
                shown = value + (f" with {listed(others)}" if others else "") if prop != "founder" else listed(founders)
                if prop in ("in", "born_in") and not value.startswith("at "):
                    shown = f"in {value}"
                if prop == "in":
                    shown = {"P159": "based ", "P115": "at home "}.get(source.split()[0], "") + shown
                facts[prop].append((cells[4], verb, shown, cells[2], source, "was" in notes))
draw = random.Random(a.seed)
picked = [fact for n, prop in enumerate(sorted(facts)) for fact in draw.sample(facts[prop], a.count // len(facts) + (n < a.count % len(facts)))]
for i, (name, verb, value, item, source, was) in enumerate(picked, 1):
    link = f"([{item}](https://www.wikidata.org/wiki/{item}), {source.split()[0]})"
    if verb == "capital":
        print(f"{i}. The capital of **{name}** {'was' if was else 'is'} {value} {link}")
        continue
    if verb == "had":
        count, _, year = value.partition(";")
        value = f"{int(count):,} people" + (f" in {year}" if year else "")
    print(f"{i}. **{name}** {verb} {value} {link}")
