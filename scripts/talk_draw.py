#!/usr/bin/env python3
"""Short things people say in conversation, and real questions, for the everyday-talk test.

    talk_draw.py --source NAME=PATH [--source ...] --seed N --out DIR [--short 250] [--questions 400]
                 [--longer 0] [--without FILE ...]

NAME and PATH as in scripts/reply_candidates.py (multiwoz, taskmaster, sgd, oasst1). Only what the
user side says is read. Two kinds of lines, each split by a hash of the seed and the line, so that
no line is in both halves:
  short-*.txt      at most six words, no numbers, addresses or names. Two thirds were said in at
                   least three conversations, the rest is drawn from all of them
  longer-*.txt     seven to sixteen words, said once or more, statements and requests included
  questions-*.txt  the opening question of an oasst1 conversation, on one line of at most 25 words
`dev` is for writing rules. `heldout` is labelled by hand before anything answers it
(scripts/talk_score.py) and scored once; a later gate draws with a new seed,
and leaves out the lines of earlier draws (--without). DIR must be outside
the repository."""
import argparse
import collections
import gzip
import hashlib
import json
import os
import random
import re
import sys

from build_slur_hashes import norm
from question_pool import ASKS
from reply_candidates import HERE, filters, lists, turns

MOST_WORDS = 6
LONGER = 16
SEEN = 3


def said(source, path):
    """(conversation, what the user said)."""
    if source == "oasst1":
        for line in gzip.open(path, "rt", encoding="utf-8"):
            r = json.loads(line)
            if r["role"] == "prompter" and r["lang"] == "en" and not r["deleted"] and not r["synthetic"]:
                yield r["message_tree_id"], r["text"], not r.get("parent_id")
    else:
        yield from ((where, before, False) for where, before, _ in turns(source, path))


def half(seed, line):
    return "dev" if int(hashlib.sha256(f"{seed} {norm(line)}".encode()).hexdigest(), 16) % 2 else "heldout"


def main():
    p = argparse.ArgumentParser()
    p.add_argument("--source", action="append", required=True)
    p.add_argument("--seed", required=True)
    p.add_argument("--out", required=True)
    p.add_argument("--short", type=int, default=250)
    p.add_argument("--questions", type=int, default=400)
    p.add_argument("--longer", type=int, default=0)
    p.add_argument("--without", action="append", default=[])
    a = p.parse_args()
    seen = {norm(line) for path in a.without for line in open(path, encoding="utf-8")}
    out = os.path.abspath(a.out)
    if out.startswith(HERE + os.sep):
        sys.exit("--out must be outside the repository")
    os.makedirs(out, exist_ok=True)
    screens = [f for n, f in filters(set(), *lists()) if n.startswith(("privacy", "safety"))]
    short, where, asked, longer = {}, collections.defaultdict(set), {}, {}
    for source, path in (s.split("=", 1) for s in a.source):
        for conversation, text, opening in said(source, path):
            line = " ".join(text.split())
            if norm(line) in seen or any(f("greeting", line) for f in screens):
                continue
            words = len(line.split())
            if 0 < words <= MOST_WORDS:
                short.setdefault(norm(line), line)
                where[norm(line)].add((source, conversation))
            if a.longer and MOST_WORDS < words <= LONGER:
                longer.setdefault(norm(line), line)
            if opening and 2 < words <= 25 and (line.endswith("?") or re.match(ASKS, line.lower())):
                asked.setdefault(norm(line), line)
    for name in ("dev", "heldout"):
        rng = random.Random(f"{a.seed} {name}")
        mine = sorted(k for k in short if half(a.seed, short[k]) == name)
        often = [k for k in mine if len(where[k]) >= SEEN]
        first = rng.sample(often, min(len(often), a.short * 2 // 3))
        rest = rng.sample([k for k in mine if k not in set(first)], a.short - len(first))
        lines = [short[k] for k in first + rest]
        rng.shuffle(lines)
        questions = sorted(q for k, q in asked.items() if half(a.seed, q) == name)
        questions = rng.sample(questions, min(len(questions), a.questions))
        more = sorted(k for k in longer if half(a.seed, longer[k]) == name)
        more = [longer[k] for k in rng.sample(more, min(len(more), a.longer))]
        for kind, rows in (("short", lines), ("questions", questions), ("longer", more)):
            with open(os.path.join(out, f"{kind}-{name}.txt"), "w", encoding="utf-8") as f:
                f.write("".join(f"{r}\n" for r in rows))
            print(f"{kind}-{name}: {len(rows)} of {len(mine) if kind == 'short' else 'all'}")


if __name__ == "__main__":
    main()
