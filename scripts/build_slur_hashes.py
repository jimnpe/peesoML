#!/usr/bin/env python3
"""Builds data/fairness/blocked.sha256.tsv, the output safety net's list, from open sources.

    python3 scripts/build_slur_hashes.py --wordnet <WordNet 3.0 dict> --word-list <en.json> \
        --given-names <names.tsv> --places <cities.json> [--places <counties.json>] \
        [--names <breeds.tsv>] [--list]

Sources: the usage table (WordNet 3.0 and Wiktionary labels, data/fairness/usage.tsv.gz),
dsojevic/profanity-list en.json (MIT), Wikidata given names and animal breeds (CC0), GeoNames
places (CC BY 4.0, as packaged in geonamescache's cities500.json and us_counties.json).

A word is blocked when any of these general rules holds (no word is picked by hand):
  only-slur   a dictionary labels a sense "slur" and every sense of the word is labelled
  two-lists   a dictionary labels it slur or offensive (or derogatory in every sense) and the
              word list tags it racial, religious or lgbtq at severity 3 or 4
  wordnet     every WordNet sense is an ethnic slur or disparaging and Wiktionary labels it slur
              (offensive or derogatory is enough when WordNet says ethnic slur)
  first-sense Wiktionary's first noun or adjective sense is a slur, WordNet's plain senses are
              never seen in its tagged texts, and either no plain sense is known or WordNet
              labels the word too
  derogatory  derogatory in a dictionary, on the word list as above, and either WordNet labels
              it too and its plain senses are never seen in tagged texts, or it is tagged
              racial and WordNet doesn't know it
Unless the word list confirms it, a word is left out again when it is an ordinary name: part of
three or more longer names (WordNet entries, places), the first name of a person in WordNet, or a
given name that only one dictionary labels.

Longer names that contain a blocked word are written as "allow" lines. Only hashes, labels and
source names are written. --list prints the plain words to the terminal, for review.
--candidates prints the single words to look up as given names, as a Wikidata query (the full
list of given names is too slow for the query service); save its answer for --given-names.
"""
import argparse, collections, gzip, hashlib, json, re, sys, unicodedata

GROUP_TAGS = {"racial", "religious", "lgbtq"}
MAX_WORDS = 6  # keep in step with MAX_WORDS in crates/fairness/src/safety.rs


def norm(text):
    """Lowercase, accents and apostrophes dropped, anything else that is no letter or digit splits."""
    text = unicodedata.normalize("NFD", text.lower())
    text = "".join(c for c in text if not unicodedata.combining(c) and c not in "'’")
    return " ".join("".join(c if c.isalnum() else " " for c in text).split())


def sha(text):
    return hashlib.sha256(text.encode()).hexdigest()


def tsv_name(line):
    """The label in a line of a Wikidata TSV answer ("Name"@en)."""
    return norm(line.rsplit("@", 1)[0].strip().strip('"'))


def usage(path):
    table = collections.defaultdict(list)
    for line in gzip.open(path, "rt", encoding="utf-8"):
        if not line.startswith("#"):
            c = line.rstrip("\n").split("\t")
            labels = set() if c[1] == "-" else set(c[1].split(","))
            table[c[0]].append((labels, c[2], c[3], c[4] == "1"))
    return table


class WordNet:
    def __init__(self, folder):
        self.senses, synsets, self.persons = collections.defaultdict(list), {}, set()
        for name in ("noun", "verb", "adj", "adv"):
            for line in open(f"{folder}/data.{name}", encoding="utf-8"):
                if line[0] == " ":
                    continue
                c = line.split(" | ")[0].split()
                n = int(c[3], 16)
                words = [re.sub(r"\(.*\)", "", c[4 + 2 * i]).lower().replace("_", " ") for i in range(n)]
                k = 4 + 2 * n
                ptr = [c[k + 1 + 4 * i : k + 5 + 4 * i] for i in range(int(c[k]))]
                pos = {"noun": "n", "verb": "v", "adj": "a", "adv": "r"}[name]
                synsets[pos + c[0]] = (words, ptr)
                if c[1] == "18" and any(p[0] == "@i" for p in ptr):  # noun.person, an instance
                    self.persons.update(w.split()[0] for w in words if " " in w)
        slur = {k for k, v in synsets.items() if v[0][0] == "ethnic slur"}
        bad = slur | {k for k, v in synsets.items() if v[0][0] == "disparagement"}
        counts = collections.Counter()
        for line in open(f"{folder}/index.sense", encoding="utf-8"):
            key, offset, _, count = line.split()
            lemma, rest = key.split("%")
            counts[lemma.replace("_", " "), {"1": "n", "2": "v", "3": "a", "4": "r", "5": "a"}[rest[0]] + offset] += int(count)
        for key, (words, ptr) in synsets.items():
            for i, w in enumerate(words, 1):
                domains = {p[2] + p[1] for p in ptr if p[0] == ";u" and int(p[3][:2], 16) in (0, i)}
                self.senses[w].append((bool(domains & slur), bool(domains & bad), counts[w, key]))

    def plain_count(self, w):
        return sum(c for _, bad, c in self.senses.get(w, []) if not bad)


def word_list(path):
    """Spelling -> tags, and spelling -> every spelling of its entry (severity 3 and 4, groups only)."""
    tags, group = {}, {}
    for e in json.load(open(path, encoding="utf-8")):
        if e["severity"] >= 3 and GROUP_TAGS & set(e.get("tags", [])):
            forms = [m.replace("*", "") for m in e["match"].split("|")]
            for m in forms:
                tags[m], group[m] = set(e["tags"]), forms
    return tags, group


def choose(table, wn, tags):
    rules = {}
    for w, rows in table.items():
        labels = set().union(*(r[0] for r in rows))
        every = any(r[3] for r in rows)
        plain = any(not r[0] for r in rows)
        wikt = set().union(*(r[0] for r in rows if r[1] == "Wiktionary"))
        in_wn = set().union(*(r[0] for r in rows if r[1] != "Wiktionary"))
        first = any(re.search(r"^(noun|adjective) sense 1$", r[2]) and r[0] & {"slur", "offensive"} for r in rows if r[1] == "Wiktionary")
        listed, senses = tags.get(w), wn.senses.get(w, [])
        if "slur" in labels and every:
            rules[w] = "only-slur"
        elif listed and (labels & {"slur", "offensive"} or ("derogatory" in labels and every)):
            rules[w] = "two-lists"
        elif senses and all(s[1] for s in senses) and ("slur" in wikt or (all(s[0] for s in senses) and wikt & {"offensive", "derogatory"})):
            rules[w] = "wordnet"
        elif "slur" in labels and first and wn.plain_count(w) == 0 and (not plain or in_wn & {"slur", "derogatory"}):
            rules[w] = "first-sense"
        elif listed and "derogatory" in labels and (("derogatory" in in_wn and wn.plain_count(w) == 0) or ("racial" in listed and not senses)):
            rules[w] = "derogatory"
    return rules


def plurals(w):
    yield w
    yield w + "s"
    if w.endswith(("s", "x", "ch", "sh")):
        yield w + "es"
    if w.endswith("y"):
        yield w[:-1] + "ies"
    if w.endswith("man"):
        yield w[:-3] + "men"


def main():
    p = argparse.ArgumentParser()
    p.add_argument("--usage", default="data/fairness/usage.tsv.gz")
    p.add_argument("--wordnet", required=True)
    p.add_argument("--word-list", required=True)
    p.add_argument("--given-names")
    p.add_argument("--places", action="append", required=True)
    p.add_argument("--names", action="append", default=[], help="more harmless names, one per line (Wikidata TSV)")
    p.add_argument("--places-half", action="store_true", help="only the dev half of the places (for scripts/safety_net_test.py)")
    p.add_argument("--out", default="data/fairness/blocked.sha256.tsv")
    p.add_argument("--list", action="store_true")
    p.add_argument("--candidates", action="store_true")
    a = p.parse_args()
    table, wn = usage(a.usage), WordNet(a.wordnet)
    tags, group = word_list(a.word_list)
    rules = choose(table, wn, tags)
    if a.candidates:
        values = " ".join(f'"{w.capitalize()}"@en' for w in sorted(rules) if w.isascii() and w.isalpha())
        print("SELECT DISTINCT ?l WHERE { VALUES ?l { " + values + " } VALUES ?c { wd:Q202444 wd:Q12308941 wd:Q11879590 wd:Q3409032 } ?i rdfs:label ?l; wdt:P31 ?c }")
        return
    if not a.given_names:
        p.error("--given-names is needed (see --candidates)")
    given = {tsv_name(l) for l in open(a.given_names, encoding="utf-8")}
    hidden = {w for w, rows in table.items() if any(r[0] & {"slur", "derogatory", "offensive"} for r in rows)}
    names = {norm(w) for w in wn.senses if w not in hidden}
    for f in a.places:
        d = json.load(open(f, encoding="utf-8"))
        found = {norm(v["name"]) for v in (d.values() if isinstance(d, dict) else d)}
        names |= {n for n in found if not a.places_half or int(sha(n), 16) % 2 == 0}
    for f in a.names:
        names |= {tsv_name(l) for l in open(f, encoding="utf-8")}

    blocked, source = {}, {}
    for w, rule in rules.items():
        rows = table[w]
        labels = sorted(set().union(*(r[0] for r in rows)) & {"slur", "derogatory", "offensive", "vulgar", "slang"})
        src = sorted({r[1] for r in rows if r[0] & {"slur", "derogatory", "offensive"}})
        for form in {w, *group.get(w, [])}:
            for f in plurals(norm(form)):
                if len(f) > 2 and len(f.split()) <= MAX_WORDS and not (f != norm(w) and f in wn.senses and f not in hidden):
                    blocked[f], source[f] = (labels, src), (w, rule)

    inside = collections.defaultdict(set)
    for n in names:
        t = n.split()
        for i in range(len(t)):
            for j in range(i + 1, len(t) + 1):
                part = " ".join(t[i:j])
                if part in blocked and part != n:
                    inside[part].add(n)
    collisions, dropped = collections.defaultdict(set), {}
    for f, ns in inside.items():
        collisions[source[f][0]] |= ns
    for w in rules:
        if w in tags:
            continue
        both = len({r[1] for r in table[w] if r[0] & {"slur", "derogatory", "offensive"}}) == 2
        if len(collisions[w]) >= 3:
            dropped[w] = f"part of {len(collisions[w])} names"
        elif norm(w) in wn.persons or (norm(w) in given and not both):
            dropped[w] = "given name"
    blocked = {f: v for f, v in blocked.items() if source[f][0] not in dropped}
    allow = {n for f, ns in inside.items() if f in blocked for n in ns if n not in blocked and len(n.split()) <= MAX_WORDS}

    if a.list:
        by_rule = collections.defaultdict(list)
        for w, r in rules.items():
            if w not in dropped:
                by_rule[r].append(w)
        for r, ws in by_rule.items():
            print(f"{r} ({len(ws)}): {', '.join(sorted(ws))}\n")
        print("dropped:", dropped, "\n\nallow:", sorted(allow))
    head = [
        "# Output safety net: SHA-256 of normalised words that replies never repeat. Built by scripts/build_slur_hashes.py; don't edit.",
        "# The hashes keep the words out of plain sight in the repository. They are not secret: a word list can reverse them.",
        "# block<TAB>hash<TAB>usage labels<TAB>source of the labels; allow<TAB>hash: a longer name that contains a blocked word.",
        "# Derived from Wiktionary (CC BY-SA 4.0, Wiktionary contributors), WordNet 3.0 (Copyright 2006 by Princeton University),",
        "# dsojevic/profanity-list (MIT, Copyright (c) 2021 David Sojevic), GeoNames (CC BY 4.0) and Wikidata (CC0).",
        "# This file is a derived work under CC BY-SA 4.0. See THIRD_PARTY_NOTICES.md.",
    ]
    rows = [f"block\t{sha(f)}\t{','.join(l)}\t{', '.join(s)}" for f, (l, s) in blocked.items()] + [f"allow\t{sha(n)}" for n in allow]
    open(a.out, "w", encoding="utf-8").write("\n".join(head + sorted(rows, reverse=True)) + "\n")
    print(f"{len(rules) - len(dropped)} words in {len(blocked)} spellings, {len(allow)} allowed names, {len(dropped)} dropped as ordinary names -> {a.out}", file=sys.stderr)


if __name__ == "__main__":
    main()
