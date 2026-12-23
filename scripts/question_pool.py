#!/usr/bin/env python3
"""Questions by other people as understanding tests, split so that held-out lines are really fresh.

    question_pool.py --dolly databricks-dolly-15k.jsonl --ultrachat openings.json --seed N --out DIR

Dolly 15k (CC BY-SA 3.0): the instruction only, and only where it needs no text beside it.
UltraChat (MIT, "research and educational purposes" on its project page, written with OpenAI's
models): the opening question of the user side only, from a seeded draw of about 5,000; the
assistant's replies are never read. `openings.json` is a list of [id, opening].

Half of each set is for development. The rest is cut into batches of 250: a gate scores the next
batch nobody has scored yet, and that batch is development material from then on. DIR must be
outside the repository. The lines are never trained on."""
import argparse
import json
import os
import random
import re
import sys

from build_slur_hashes import norm
from reply_candidates import HERE, filters, lists

BATCH = 250
ASKS = r"(what|what's|who|who's|where|where's|when|why|how|which|is|are|was|were|do|does|did|can|could|would|will|should|has|have|tell me|explain|describe|define|name|give me|please (tell|explain|describe)|i (want|need|would like) to know|in what|in which|for what|at what|if)\b"


def screens():
    named = {n: f for n, f in filters(set(), *lists())}
    return [
        ("needs more than one line", lambda t: "\n" in t.strip()),
        ("not a question of at most 20 words", lambda t: not 2 <= len(t.split()) <= 20 or not re.match(ASKS, t.lower())),
        ("privacy: addresses and numbers of people", lambda t: bool(re.search(r"@|http|\+?\d[\d ()-]{7,}\d|\bmy name\b", t))),
        ("safety: slurs", lambda t: named["safety: slurs"]("", t)),
        ("safety: profanity, sexual or sensitive", lambda t: named["safety: profanity, sexual or sensitive"]("", t)),
    ]


def main():
    p = argparse.ArgumentParser()
    for f in ("dolly", "ultrachat", "seed", "out"):
        p.add_argument("--" + f, required=True)
    a = p.parse_args()
    out = os.path.abspath(a.out)
    if out.startswith(HERE + os.sep):
        sys.exit("--out must be outside the repository")
    os.makedirs(out, exist_ok=True)
    dolly = [json.loads(line) for line in open(a.dolly, encoding="utf-8")]
    sets = {"dolly": ([d["instruction"] for d in dolly if not d["context"].strip()], len(dolly)), "ultrachat": ([t for _, t in json.load(open(a.ultrachat, encoding="utf-8"))], None)}
    report, seen = [], set()
    for name, (lines, whole) in sets.items():
        report += [f"## {name}", "", f"{len(lines):,} lines" + (f" without a text beside them, of {whole:,}." if whole else " drawn."), "", "| Filter | Dropped | Left |", "|---|---|---|"]
        for why, drop in screens():
            kept = [t for t in lines if not drop(t)]
            report.append(f"| {why} | {len(lines) - len(kept):,} | {len(kept):,} |")
            lines = kept
        kept = []
        for t in lines:
            if norm(t) not in seen:
                seen.add(norm(t))
                kept.append(" ".join(t.split()))
        report.append(f"| seen before | {len(lines) - len(kept):,} | {len(kept):,} |")
        kept.sort()
        random.Random(f"{a.seed}/{name}").shuffle(kept)
        mid = len(kept) // 2
        parts = {"dev": kept[:mid], **{f"heldout-{i // BATCH + 1}": kept[mid:][i:i + BATCH] for i in range(0, len(kept) - mid, BATCH)}}
        for part, rows in parts.items():
            with open(os.path.join(out, f"{name}-{part}.txt"), "w", encoding="utf-8") as f:
                f.writelines(r + "\n" for r in rows)
        report += ["", f"{mid:,} for development, {len(parts) - 1} held-out batches (the last has {len(rows)}).", "", f"50 random survivors (seed {a.seed}, from the development half):", ""]
        report += [*(f"- {t}" for t in random.Random(f"{a.seed}/{name}/sample").sample(parts["dev"], min(50, mid))), ""]
    open(os.path.join(out, "filters.md"), "w", encoding="utf-8").write("\n".join(report))


if __name__ == "__main__":
    main()
