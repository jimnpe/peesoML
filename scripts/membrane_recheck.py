#!/usr/bin/env python3
"""The second round of marking for the membrane's matcher: questions to look at again, and a blind
random sample of matches that were counted as correct, both in plain words.

usage: membrane_recheck.py <questions.json> <suggestions.csv> <matcher folder> <conceptnet-near.tsv>
                           <world.almanac> <out folder> <key.tsv> [seed]

- `questions.json` of the out folder: the questions named in suggestions.csv, options in the order
  they had, and the sample. `suggestions.json`: the suggested answers, kept apart from both the
  first marks and the final answers.
- Which option of the sample is the matcher's only goes into key.tsv.
"""
import csv
import difflib
import json
import random
import re
import sys
from pathlib import Path

from membrane_sheets import PAIRS, rows, said_by_conceptnet, said_by_wikidata

SAMPLE = {"conceptnet-to-wikidata": 34, "wikidata-to-dictionary": 33, "conceptnet-to-dictionary": 33}
SPEECH = {"n": "a noun", "v": "a verb", "a": "an adjective", "s": "an adjective", "r": "an adverb"}
# WordNet's own groups of meanings, as they stand in ConceptNet's IDs.
GROUPS = {
    "act": "something people do", "animal": "an animal", "artifact": "something made by people", "attribute": "a quality of something",
    "body": "a part of the body", "cognition": "something in the mind, such as an idea or a field of study", "communication": "something said, written or shown",
    "event": "something that happens", "feeling": "a feeling", "food": "food or drink", "group": "a group of people or things", "location": "a place",
    "motive": "a reason to act", "object": "a natural object", "person": "a person", "phenomenon": "a natural event or force", "plant": "a plant",
    "possession": "something owned, or money", "process": "a process", "quantity": "an amount or a unit", "relation": "how things relate",
    "shape": "a shape", "state": "a state or condition", "substance": "a substance", "time": "a time", "tops": "a very general thing",
}
ACTIONS = {
    "body": "caring for the body", "change": "changing", "cognition": "thinking", "communication": "saying or telling", "competition": "competing or fighting",
    "consumption": "eating, drinking or using up", "contact": "touching, hitting or holding", "creation": "making", "emotion": "feeling", "motion": "moving",
    "perception": "seeing, hearing or sensing", "possession": "having, giving or taking", "social": "dealing with people", "stative": "being or staying", "weather": "the weather",
}


def plain_name(name, source):
    """A ConceptNet or Wikidata name without its codes: (name, what the code says, page)."""
    if source == "Wikidata":
        return wikidata_entry(name)[:3]
    m = re.fullmatch(r"(.+) \(([nvasr])(?:, (.+))?\)", name)
    if not m:
        return name, "", ""
    word, speech, group = m[1], m[2], m[3]
    if not group:
        return word, SPEECH[speech], ""
    if speech == "v":
        return word, f"a verb, about {ACTIONS.get(group, group)}", ""
    return word, GROUPS.get(group) and f"a noun for {GROUPS[group]}" or f"the one about: {group}", ""


def wikidata_entry(text):
    m = re.match(r"(.*?) \((?:([^:]*?), )?(Q\d+)\)(?:: (.*))?$", text)
    if not m:
        return text, "", "", ""
    kind = {"taxon": "a kind of living thing", "human": "a person", "Wikimedia disambiguation page": "only a list of things with this name, not a thing itself"}.get(m[2] or "", m[2] or "")
    return m[1], kind, f"https://www.wikidata.org/wiki/{m[3]}", m[4] or ""


def option(text, source):
    if source == "Wikidata":
        name, kind, link, facts = wikidata_entry(text)
        return {"name": name, "kind": kind, "text": facts, "link": link}
    word = re.fullmatch(r'the word "(.+?)"(?:: (.*))?', text)
    if word:
        return {"name": word[1], "kind": "", "text": word[2] or "nothing more is said about it", "link": ""}
    name, _, text = text.partition(": ")
    return {"name": name, "kind": "", "text": text, "link": ""}


def question(q):
    name, what, link = plain_name(q["name"], q["from"])
    return {**q, "name": name, "what": what, "link": link, "options": [option(o, q["to"]) for o in q["options"]]}


def sample(folder, near, almanac, rng):
    """Random matches the answer key agrees with, each beside others that look like it."""
    items, out, key = said_by_wikidata(almanac), [], ["#question\tsource pair\toption\tid\tis matcher's\tis key's\tclass"]
    more = lambda ident, shown: f"{shown}: {items[ident]}" if items.get(ident) else shown
    drawn = []
    for pair, n in SAMPLE.items():
        table = rows(folder / f"{pair}.without-wordnet.held-out.tsv")
        pool = {i: s for r in table for i, s in [(r["chosen"], r["chosen shown"])] if i}
        drawn += [(pair, r, pool) for r in rng.sample([r for r in table if r["outcome"] == "Right"], n)]
    rng.shuffle(drawn)
    said = said_by_conceptnet(near, {r["left"] for _, r, _ in drawn if r["left"].startswith("/c/")})
    said.update(items)
    for n, (pair, r, pool) in enumerate(drawn, 1):
        stated = dict(zip(r["stated"].split(), r["stated shown"].split(" / ")))
        options = {r["chosen"]: r["chosen shown"], **stated}
        for o in filter(None, r["other candidates"].split(" // ")):
            if len(options) < 4:
                options.setdefault(*o.split("|", 1))
        # An easy match has no rival: the closest spelled ones keep it from being given away.
        short = lambda s: re.split(r": | \(", s)[0].lower()
        names = {}
        for i, s in pool.items():
            names.setdefault(short(s), (i, s))
        for near_name in difflib.get_close_matches(short(r["chosen shown"]), names, n=8, cutoff=0.3):
            if len(options) < 4:
                options.setdefault(*names[near_name])
        order = list(options.items())
        rng.shuffle(order)
        left, right = PAIRS[pair]
        out.append({"id": f"new-{n:03}", "set": "new", "from": left, "to": right, "name": r["left shown"], "says": said.get(r["left"], ""), "options": [more(*o) for o in order]})
        key += [f"new-{n:03}\t{pair}\t{i}\t{o[0]}\t{o[0] == r['chosen']}\t{o[0] in stated}\t{r['class']}" for i, o in enumerate(order)]
    return out, key


def main():
    first, suggested, folder, near, almanac, out, key_path = map(Path, sys.argv[1:8])
    rng = random.Random(int(sys.argv[8]) if len(sys.argv) > 8 else 20270506)
    asked = {q["id"]: q for q in json.loads(first.read_text())}
    table = list(csv.DictReader(suggested.open(encoding="utf-8-sig")))
    numbers = next(c for c in table[0] if c.startswith("suggested option numbers"))
    suggestions = {}
    for r in table:
        picks = [int(x) for x in r[numbers].split(",") if x.strip()]
        if picks or r["suggested answer"] == "None of these":
            suggestions[r["question"]] = {"answer": "these" if picks else "none", "picks": picks}
    again = [{**asked[r["question"]], "set": "again"} for r in table]
    new, key = sample(folder, near, almanac, rng)
    out.mkdir(parents=True, exist_ok=True)
    (out / "questions.json").write_text(json.dumps([question(q) for q in again + new], ensure_ascii=False, indent=0))
    (out / "suggestions.json").write_text(json.dumps(suggestions, indent=0))
    key_path.write_text("\n".join(key) + "\n")
    print(len(again), "to look at again,", len(suggestions), "with a suggestion;", len(new), "new")


if __name__ == "__main__":
    main()
