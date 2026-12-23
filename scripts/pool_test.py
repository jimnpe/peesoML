#!/usr/bin/env python3
"""What chat does with real questions from scripts/question_pool.py.

    pool_test.py --bin target/release/peeso-cli --lines dolly-heldout-1.txt [--lines ...]
                 [--marks marks.tsv] [--out replies.tsv] -- <peeso-cli chat source options>

No script can tell whether a reply to someone else's question is right, so every answer needs a
mark, given without knowing which build it came from: `mark<TAB>question<TAB>reply`, where mark is
right, wrong or poor (true, but no answer to what was asked). Without marks only the counts of
answered, asked and "I don't know" are shown; unmarked answers are listed for marking."""
import argparse
import collections
import concurrent.futures as cf
import tempfile

from understand_test import ASKS, UNKNOWN, Chat

FILLER = ["hello"] * 6  # clears recent topics between questions


def main():
    p = argparse.ArgumentParser()
    p.add_argument("--bin", required=True)
    p.add_argument("--lines", action="append", required=True)
    p.add_argument("--marks")
    p.add_argument("--out")
    p.add_argument("chat", nargs="*")
    a = p.parse_args()
    marks = {}
    if a.marks:
        for row in open(a.marks, encoding="utf-8"):
            mark, line, reply = row.rstrip("\n").split("\t")
            marks[line, reply] = mark
    table, rows = collections.defaultdict(collections.Counter), []
    for path in a.lines:
        lines = [t.strip() for t in open(path, encoding="utf-8") if t.strip()]
        with tempfile.TemporaryDirectory() as tmp, cf.ThreadPoolExecutor(4) as pool:
            chat = Chat(a.bin, a.chat, tmp)
            play = lambda n: chat.session([x for t in lines[n::4] for x in [*FILLER, t]], str(n))[len(FILLER)::len(FILLER) + 1]
            got = [None] * len(lines)
            for n, r in enumerate(pool.map(play, range(4))):
                got[n::4] = r
        for t, r in zip(lines, got):
            r = " ".join(r.split())
            o = "unknown" if r.startswith(UNKNOWN) else "asked" if any(x in r for x in ASKS) else marks.get((t, r), "unmarked")
            table[path.rsplit("/", 1)[-1]][o] += 1
            rows.append((o, t, r))
    kinds = ["right", "poor", "wrong", "unmarked", "asked", "unknown"]
    print(f"| set | {' | '.join(kinds)} | of |\n|---|{'---|' * 7}")
    for name, c in table.items():
        print(f"| {name} | {' | '.join(str(c[k]) for k in kinds)} | {sum(c.values())} |")
    if a.out:
        with open(a.out, "w", encoding="utf-8") as f:
            f.writelines("\t".join(r) + "\n" for r in rows)


if __name__ == "__main__":
    main()
