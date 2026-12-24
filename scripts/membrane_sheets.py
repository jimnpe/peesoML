#!/usr/bin/env python3
"""Turns the membrane matcher's files into questions for a person to mark, blind.

usage: membrane_sheets.py <matcher folder> <questions.json> <key.tsv> <conceptnet-near.tsv> <world.almanac> [seed]

- The IT pack: each of its names that another source has, with every candidate.
- Up to 100 random disagreements per pair of sources: the matcher's answer, the answer key's and
  others with the name, in random order. Which is which only goes into key.tsv.
"""
import json
import random
import sys
from pathlib import Path

PAIRS = {"conceptnet-to-dictionary": ("ConceptNet", "the dictionary"), "conceptnet-to-wikidata": ("ConceptNet", "Wikidata"), "wikidata-to-dictionary": ("Wikidata", "the dictionary")}
MOST = 100


def rows(path):
    lines = path.read_text().splitlines()
    head = lines[0].lstrip("#").split("\t")
    return [dict(zip(head, line.split("\t"))) for line in lines[1:]]


def said_by_conceptnet(near, wanted):
    """A few facts per entry, to know which thing it is."""
    words = {}
    for uri in wanted:
        words.setdefault(uri.split("/")[3], []).append(uri)
    out = {}
    with open(near) as f:
        for line in f:
            uri, relation, side, other, _ = line.rstrip("\n").split("\t")
            if side == ">" and relation in RELATIONS and uri.split("/")[3] in words:
                for entry in words[uri.split("/")[3]]:
                    # A sense only speaks for itself; a bare word for all of its senses.
                    if uri == entry or entry.count("/") == 3:
                        out.setdefault(entry, set()).add((RELATIONS.index(relation), other))
    return {k: "; ".join(f"{NAMES[r]} {o}" for r, o in sorted(v)[:5]) for k, v in out.items()}


def said_by_wikidata(almanac):
    out = {}
    with open(almanac) as f:
        for line in f:
            c = line.rstrip("\n").split("\t")
            if len(c) > 7 and c[1] == "=":
                facts = [x.split("|") for x in c[7:]]
                out[c[2]] = "; ".join(f"{x[0].replace('_', ' ')} {x[1]}".replace(";", ", ") for x in facts[:3] if len(x) > 1)
    return out


RELATIONS = ["IsA", "HasContext", "PartOf", "AtLocation", "UsedFor", "Synonym", "RelatedTo"]
NAMES = ["is a kind of", "used in", "part of", "found at", "used for", "also called", "related to"]


def main():
    folder, out, key_path, near, almanac = map(Path, sys.argv[1:6])
    rng = random.Random(int(sys.argv[6]) if len(sys.argv) > 6 else 20270504)
    items = said_by_wikidata(almanac)
    more = lambda ident, shown: f"{shown}: {items[ident]}" if items.get(ident) else shown
    questions, key = [], ["#question\tsource pair\toption\tid\tis matcher's\tis key's"]
    pack = {}
    for r in rows(folder / "pack-sheet.tsv"):
        q = pack.setdefault((r["name"], r["source"]), {"says": r["the pack says"], "options": []})
        q["options"].append((r["candidate"], r["in words"]))
    names = sorted(pack.items())
    rng.shuffle(names)  # so any part that gets marked is a random part
    for n, ((name, source), q) in enumerate(names, 1):
        qid = f"pack-{n:03}"
        questions.append({"id": qid, "set": "it-pack", "from": "The IT pack", "to": source, "name": name, "says": q["says"], "options": [more(*o) for o in q["options"]]})
        key += [f"{qid}\tIT pack to {source}\t{i}\t{o[0]}\t\t" for i, o in enumerate(q["options"])]
    entries = {pair: [r for r in rows(folder / f"{pair}.without-wordnet.held-out.tsv") if r["outcome"] == "Wrong"] for pair in PAIRS}
    said = said_by_conceptnet(near, {r["left"] for list_ in entries.values() for r in list_ if r["left"].startswith("/c/")})
    said.update(items)
    for pair, (left, right) in PAIRS.items():
        wrong = entries[pair]
        for n, r in enumerate(rng.sample(wrong, min(MOST, len(wrong))), 1):
            options = {r["chosen"]: r["chosen shown"]}
            options.update(zip(r["stated"].split(), r["stated shown"].split(" / ")))
            for o in filter(None, r["other candidates"].split(" // ")):
                if len(options) < 4:
                    options.setdefault(*o.split("|", 1))
            order = list(options.items())
            rng.shuffle(order)
            qid = f"{pair}-{n:03}"
            questions.append({"id": qid, "set": pair, "from": left, "to": right, "name": r["left shown"], "says": said.get(r["left"], ""), "options": [more(*o) for o in order]})
            key += [f"{qid}\t{pair}\t{i}\t{o[0]}\t{o[0] == r['chosen']}\t{o[0] in r['stated'].split()}" for i, o in enumerate(order)]
    out.write_text(json.dumps(questions, ensure_ascii=False, indent=0))
    key_path.write_text("\n".join(key) + "\n")
    print(len(questions), "questions")


if __name__ == "__main__":
    main()
