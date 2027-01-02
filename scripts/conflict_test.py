#!/usr/bin/env python3
"""What chat answers about facts that contradict each other, with and without the list of them.

    conflict_test.py --bin target/release/peeso-cli --conflicts conceptnet.hdc.conflicts
                     --image conceptnet.hdc --seed N --split dev|heldout [--each 40] [--out changes.tsv]
                     -- <other peeso-cli chat source options>

No example is picked by hand: `peeso-cli conflicts` finds the conflicts, a hash of the seed and the
pair splits them into halves, and each asks the questions that could show either fact. The same build
answers twice, once from a copy of the image without the list. Changed replies are printed for
marking; every reply that was the same is only counted. --skip leaves out the pairs of an earlier
list, which have been scored before. As many questions about facts without a
conflict are the control: their replies must not change."""
import argparse
import collections
import concurrent.futures as cf
import glob
import hashlib
import os
import random
import tempfile

from understand_test import Chat

FILLER = ["hello"] * 6  # clears recent topics between questions


def questions(kind, a, b):
    x, y, z = a[0], a[2], b[2]
    if kind == "opposite":
        return [f"is {x} {y}?", f"is {x} {z}?", f"what is {x}?"]
    if kind == "negative":
        return [f"is {x} {y}?" if "HasProperty" in a[1] else f"can {x} {y}?", f"what is {x}?"]
    if kind == "synonym-antonym":
        return [f"what is the opposite of {x}?", f"what is the opposite of {y}?", f"what is {x}?", f"what is {y}?"]
    return [f"what is {x}?", f"what is {y}?"]


def rows_of(path):
    return [line.rstrip("\n").split("\t") for line in open(path, encoding="utf-8") if not line.startswith("#") and line.strip()]


def half_key(c):
    return "|".join([c[1]] + sorted([" ".join(c[2:5]), " ".join(c[8:11])]))


def half(seed, c):
    return "dev" if int(hashlib.sha256(f"{seed}/{half_key(c)}".encode()).hexdigest(), 16) % 2 == 0 else "heldout"


def main():
    p = argparse.ArgumentParser()
    for flag in ("--bin", "--conflicts", "--image", "--seed"):
        p.add_argument(flag, required=True)
    p.add_argument("--split", choices=["dev", "heldout"], default="dev")
    p.add_argument("--each", type=int, default=40, help="at most this many conflicts of a kind")
    p.add_argument("--skip", help="an earlier list: its pairs are not asked about")
    p.add_argument("--out")
    p.add_argument("chat", nargs="*")
    a = p.parse_args()
    rng = random.Random(f"{a.seed}/{a.split}")
    every = rows_of(a.conflicts)
    used = {half_key(c) for c in rows_of(a.skip)} if a.skip else set()
    kinds = collections.defaultdict(list)
    for c in every:
        if half(a.seed, c) == a.split and half_key(c) not in used:
            kinds[c[1]].append(c)
    asked = collections.OrderedDict()
    for kind in sorted(kinds):
        for c in rng.sample(kinds[kind], min(a.each, len(kinds[kind]))):
            for q in questions(kind, c[2:8], c[8:14]):
                asked.setdefault(q, (kind, "\t".join(c)))
    known = {n for c in every for n in (c[2], c[4], c[8], c[10])}
    names = [line.rstrip("\n").split("\t")[1] for line in open(f"{a.image}.names", encoding="utf-8")]
    for x in rng.sample(names, len(asked) * 2):
        if x not in known and sum(k == "control" for k, _ in asked.values()) < len(asked) / 2:
            asked.setdefault(f"what is {x}?", ("control", ""))
    lines, got = list(asked), {}
    with tempfile.TemporaryDirectory() as tmp:
        for name in ("without", "with"):
            os.makedirs(os.path.join(tmp, name))
            image = os.path.join(tmp, name, "image.hdc")
            for f in glob.glob(glob.escape(a.image) + "*"):
                if not f.endswith(".conflicts"):
                    os.symlink(os.path.abspath(f), image + f[len(a.image):])
            if name == "with":
                os.symlink(os.path.abspath(a.conflicts), image + ".conflicts")
        def play(job):
            name, n = job
            chat = Chat(a.bin, ["--concepts", os.path.join(tmp, name, "image.hdc"), *a.chat], os.path.join(tmp, name))
            part = lines[n::2]
            return name, part, chat.session([t for q in part for t in [*FILLER, q]], str(n))[len(FILLER)::len(FILLER) + 1]
        with cf.ThreadPoolExecutor(4) as pool:
            for name, part, replies in pool.map(play, [(v, n) for v in ("without", "with") for n in (0, 1)]):
                got.update({(name, q): " ".join(r.split()) for q, r in zip(part, replies)})
    same, rows = collections.Counter(), []
    for q, (kind, c) in asked.items():
        before, after = got["without", q], got["with", q]
        same[kind, before == after] += 1
        if before != after:
            rows.append((kind, q, before, after, c))
    print("| conflict | questions | same reply | changed |\n|---|---|---|---|")
    for kind in [*sorted(kinds), "control"]:
        print(f"| {kind} | {same[kind, True] + same[kind, False]} | {same[kind, True]} | {same[kind, False]} |")
    for r in rows:
        print("\n" + "\n".join([f"[{r[0]}] {r[1]}", f"  before: {r[2]}", f"  after:  {r[3]}"]))
    if a.out:
        with open(a.out, "w", encoding="utf-8") as f:
            f.writelines("\t".join(r) + "\n" for r in rows)


if __name__ == "__main__":
    main()
