#!/usr/bin/env python3
"""Understanding tests on wordings no rule was written for: the phrasings of
data/understand/phrasings.tsv, changed by a seeded script.

    reworded_test.py --bin target/release/peeso-cli --concepts-file concepts.tsv --wordnet <dict dir>
                     --seed N --split dev|heldout [--show] -- <peeso-cli chat source options>

Each wording is changed in every way that applies to it:
  typo      two letters of a word swapped, or one dropped or doubled
  dropped   a small word left out ("what is bread used")
  synonym   a word replaced by one with the same meaning (WordNet: "purpose" -> "aim")
  filler    "like", "um", "actually" in the middle
  topic     the concept first ("bread, what is it used for")
The concept itself never changes. Outcomes: correct (the plain question's reply), asked (it
asks whether the plain question was meant), unknown, asked wrongly, wrong.
The halves are those of understand_test.py with --split-seed (its seed), so held-out wordings
and concepts were never used for rules or for training."""
import argparse
import collections
import concurrent.futures as cf
import os
import random
import tempfile

from understand_test import ASKS, UNKNOWN, Chat, half, rows

SMALL = "is are the a do does you can of to i that it me for".split()
FILLERS = ["like", "um", "actually", "you know", "basically"]
FILLER = ["hello"] * 6


def synonyms(folder):
    """word -> the other one-word members of its most used sense, per part of speech."""
    out = collections.defaultdict(list)
    for pos in ("noun", "verb"):
        members = {}
        for row in open(os.path.join(folder, "data." + pos), encoding="latin-1"):
            if not row.startswith("  "):
                f = row.split()
                members[f[0]] = [f[4 + 2 * i].lower() for i in range(int(f[3], 16))]
        for row in open(os.path.join(folder, "index." + pos), encoding="latin-1"):
            if not row.startswith("  "):
                f = row.split()
                first = f[-int(f[2])]
                out[f[0]] += [m for m in members[first] if m != f[0] and m.isalpha()]
    return out


def changes(text, rng, syn):
    """(name of the change, changed wording) for a wording with {x} and {y} still in it."""
    w = text.rstrip("?").split()
    out = []

    def put(name, i, new):
        out.append((name, " ".join([*w[:i], *new, *w[i + 1:]])))
    free = [i for i, t in enumerate(w) if "{" not in t]
    long = [i for i in free if len(w[i]) > 3 and w[i].isalpha()]
    if long:
        i = rng.choice(long)
        t, at = w[i], rng.randrange(1, len(w[i]) - 1)
        put("typo", i, [rng.choice([t[:at] + t[at + 1] + t[at] + t[at + 2:], t[:at] + t[at + 1:], t[:at] + t[at] + t[at:]])])
    small = [i for i in free if w[i] in SMALL]
    if small:
        put("dropped", rng.choice(small), [])
    swap = [i for i in long if syn.get(w[i])]
    if swap:
        i = rng.choice(swap)
        put("synonym", i, [rng.choice(syn[w[i]])])
    if len(w) > 2:
        i = rng.randrange(1, len(w) - 1)
        put("filler", i, [w[i], rng.choice(FILLERS)])
    slot = next((i for i, t in enumerate(w) if "{x}" in t), 0)
    if slot and "{y}" not in text:
        out.append(("topic", " ".join(["{x},", *w[:slot], "it", *w[slot + 1:]])))
    return out


def main():
    p = argparse.ArgumentParser()
    for f in ("bin", "concepts-file", "wordnet", "seed"):
        p.add_argument("--" + f, required=True)
    p.add_argument("--split-seed", default="20261223")
    p.add_argument("--split", choices=["dev", "heldout"], required=True)
    p.add_argument("--per", type=int, default=2, help="concepts per changed wording")
    p.add_argument("--show", action="store_true")
    p.add_argument("chat", nargs="*")
    a = p.parse_args()
    pairs = collections.defaultdict(list)
    for line in open(a.concepts_file, encoding="utf-8"):
        if not line.startswith("#"):
            kind, x, y = line.rstrip("\n").split("\t")
            pairs[kind].append((x, y))
    wordings = collections.defaultdict(list)
    for kind, text in rows("phrasings.tsv"):
        wordings[kind].append(text)
    syn = synonyms(a.wordnet)
    rng = random.Random(f"{a.seed}/{a.split}/reworded")
    fill = lambda t, c: t.replace("{x}", c[0]).replace("{y}", c[1])
    jobs = []
    for kind, texts in wordings.items():
        mine = half(pairs[kind], a.split_seed, a.split, "concepts/" + kind)
        changed = [c for (t,) in half([[t] for t in texts[1:]], a.split_seed, a.split, "wording/" + kind) for c in changes(t, rng, syn)]
        jobs += [(kind, name, fill(texts[0][1:], c), fill(t, c)) for name, t in changed for c in rng.sample(mine, a.per)]
    results = []
    with tempfile.TemporaryDirectory() as tmp, cf.ThreadPoolExecutor(4) as pool:
        chat = Chat(a.bin, a.chat, tmp)

        def play(n):
            part = jobs[n::4]
            got = chat.session([x for j in part for q in j[2:] for x in [*FILLER, q]], str(n))[len(FILLER)::len(FILLER) + 1]
            return list(zip(part, got[::2], got[1::2]))
        for part in pool.map(play, range(4)):
            for (kind, name, plain, line), want, reply in part:
                if want.startswith(UNKNOWN):
                    continue
                asks = any(x in reply for x in ASKS)
                meant = plain.rstrip("?") in reply
                o = "correct" if reply == want else ("asked" if meant else "asked wrongly") if asks else "unknown" if reply.startswith(UNKNOWN) else "wrong"
                results.append((kind, name, line, plain, reply, o))
    kinds = ["correct", "asked", "unknown", "asked wrongly", "wrong"]
    print(f"split {a.split}, seed {a.seed}\n\n| group | {' | '.join(kinds)} | of |\n|---|{'---|' * 6}")
    for at in (0, 1, None):
        table = collections.defaultdict(collections.Counter)
        for r in results:
            table["all" if at is None else r[at]][r[-1]] += 1
        for g, c in sorted(table.items()):
            print(f"| {g} | {' | '.join(str(c[k]) for k in kinds)} | {sum(c.values())} |")
    if a.show:
        for kind, name, line, plain, reply, o in results:
            if o != "correct":
                print(f"{o}\t{kind}/{name}\t{line}\t[{plain}]\t{reply[:140]}")


if __name__ == "__main__":
    main()
