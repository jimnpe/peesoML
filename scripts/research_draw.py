#!/usr/bin/env python3
"""Draws the held-out research questions from Mintaka's test split (CC BY 4.0) with a seed.

    research_draw.py <mintaka_test.json[,mintaka_dev.json]> <world.almanac> <seed> <per kind> [used.tsv ...] > questions.tsv

Only "generic" questions about exactly one named thing, typed in the question as Mintaka marks
it. The thing is sorted by what the almanac calls it: people ("human"), companies and other
organisations, places; anything else, or not in the almanac, is "other". Per kind `per` direct
questions, and `per` follow-ups: "what is X?" first, then the same question with "it" in place
of X, as a person would put it ("the population of it", "its capital"; a question where "it"
reads badly is not used as a follow-up), for things that are not people only, since the almanac
doesn't say "he" or "she". Questions in the `used` files (earlier draws, scored) are left out. An offer to
look up X itself is left unanswered. Half of the follow-ups answer the offer with "can you find
out?", the rest with "yes". A line that no longer fits (a "yes" after an answer) is answered
like any stray line and changes nothing.

Columns: id, kind, turn type (direct / follow), what should be searched (the name), the
answers Mintaka gives (joined with " | "), then the lines to send, joined with " || "."""
import json
import random
import re
import sys
import unicodedata

PEOPLE = {"human"}
COMPANY = {"company", "business", "enterprise", "corporation", "organization", "organisation", "brand", "conglomerate", "manufacturer", "publisher", "label", "website", "service", "platform", "studio", "developer", "airline", "bank", "retailer", "chain", "club", "team", "franchise"}
PLACE = {"city", "country", "state", "town", "island", "mountain", "river", "lake", "sea", "ocean", "province", "region", "county", "capital", "village", "municipality", "park", "desert", "volcano", "peninsula", "archipelago", "continent", "territory", "metropolis", "commune", "borough", "district", "landmark", "monument", "building", "tower", "bridge", "statue", "palace", "castle", "cathedral", "stadium", "valley", "canyon", "waterfall", "bay", "strait", "reef"}


def key(name):
    plain = unicodedata.normalize("NFKD", name.lower())
    plain = "".join(c for c in plain if not unicodedata.combining(c)).replace("&", " and ")
    plain = re.sub(r"['’‘`´.]", "", plain)
    words = re.sub(r"[^0-9a-z]+", " ", plain).split()
    if len(words) > 1 and words[0] == "the":
        words = words[1:]
    return " ".join("saint" if w == "st" else w for w in words)


def kinds(almanac, wanted):
    """What the almanac calls each wanted key: its best-known item's kind, or None."""
    best = {}
    with open(almanac, encoding="utf-8") as f:
        for line in f:
            c = line.rstrip("\n").split("\t")
            if len(c) > 5 and c[1] == "=" and c[0] in wanted:
                links = int(c[3])
                if c[0] not in best or links > best[c[0]][0]:
                    best[c[0]] = (links, c[5])
    return {k: v[1] for k, v in best.items()}


def sort_of(kind):
    if kind is None:
        return "other"
    words = set(re.split(r"[ ,]+", kind.lower()))
    if words & PEOPLE:
        return "people"
    if words & COMPANY:
        return "companies"
    if words & PLACE:
        return "places"
    return "other"


def answers(q):
    out = []
    for a in q["answer"].get("answer") or []:
        if isinstance(a, dict):
            label = (a.get("label") or {}).get("en")
            out.append(label or str(a.get("name", "")))
        else:
            out.append(str(a))
    if not out and q["answer"].get("mention"):
        out.append(q["answer"]["mention"])
    return [a for a in out if a]


# Words after which "it" reads as people say it: "the population of it", "when was it founded".
BEFORE_IT = {"of", "in", "for", "at", "on", "from", "to", "did", "does", "do", "was", "is", "were", "are", "has", "have", "had", "can", "will", "about", "with", "by", "and", "about", "into", "near", "visit", "built", "founded", "made", "owns", "won", "wrote"}


def pronoun(question, mention):
    """The question with "it" for the name, as a person would put it, or None when that can't
    be said well ("in ancient it"): "the" before the name goes with it, "X's" is "its"."""
    at = question.index(mention)
    before, after = question[:at], question[at + len(mention):]
    if after.startswith("'s ") or after.startswith("’s "):
        word, after = "its", after[2:]
    else:
        word = "it"
    if before.endswith("the ") or before.endswith("The "):
        before = before[:-4]
    last = before.split()[-1].lower() if before.split() else ""
    if before.strip() and last not in BEFORE_IT:
        return None
    if not before.strip():
        word = word.capitalize()
    return before + word + after


def main():
    data, almanac, seed, per = sys.argv[1], sys.argv[2], int(sys.argv[3]), int(sys.argv[4])
    used = {line.split("\t")[0] for path in sys.argv[5:] for line in open(path, encoding="utf-8")}
    pool = []
    for q in [q for path in data.split(",") for q in json.load(open(path, encoding="utf-8"))]:
        if q["id"] in used:
            continue
        named = [e for e in q["questionEntity"] if e.get("entityType") == "entity"]
        if q["complexityType"] != "generic" or len(named) != 1 or len(q["questionEntity"]) != 1:
            continue
        # Mintaka marks "Harry Potter's" as the mention: the name is "Harry Potter".
        mention = re.sub(r"['’]s$", "", named[0]["mention"])
        # A name, written as one: "the coldest city" names nothing.
        if mention not in q["question"] or not mention[:1].isupper() or not answers(q):
            continue
        pool.append((q, mention))
    sorts = kinds(almanac, {key(m) for _, m in pool})
    rng = random.Random(seed)
    rng.shuffle(pool)
    taken = {"people": 0, "companies": 0, "places": 0, "other": 0}
    follow = {"companies": 0, "places": 0, "other": 0}
    for q, mention in pool:
        kind = sort_of(sorts.get(key(mention)))
        row = [q["id"], kind]
        if taken[kind] < per:
            taken[kind] += 1
            lines = [q["question"], "yes"]
            row += ["direct"]
        elif kind in follow and follow[kind] < per:
            follow[kind] += 1
            reply = "can you find out?" if follow[kind] % 2 else "yes"
            again = pronoun(q["question"], mention)
            if again is None:
                follow[kind] -= 1
                continue
            lines = [f"what is {mention}?", again, reply]
            row += ["follow"]
        else:
            continue
        print("\t".join(row + [mention, " | ".join(answers(q)), " || ".join(lines)]))


if __name__ == "__main__":
    main()
