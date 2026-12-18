#!/usr/bin/env python3
"""Extra numbers for an anti-cheat run, without touching anti_cheat/.

Run anti_cheat/run.py with --keep (and note its seed), then:

    python3 scripts/anticheat_extra.py --scratch <kept dir> --seed <seed> \
        --concepts conceptnet.hdc --train-data wonder_data

It scores the same items again (same seed, same books, same made-up language) and reports, for
every predictor including the comparison arm ("counts": per-concept transition counts plus the
same carryover), similarity, recall@K and recall@K on new concepts only (next-paragraph
concepts that were not in the current paragraph), each with its standard error, and each
predictor's paired similarity difference to repeat-previous.
"""

import argparse
import json
import math
import os
import subprocess
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
PREDICTORS = ["model", "counts", "random", "most_frequent", "repeat_previous"]


def mean_se(xs):
    n = len(xs)
    if n < 2:
        return (xs[0] if xs else float("nan")), float("nan"), n
    m = sum(xs) / n
    return m, math.sqrt(sum((x - m) ** 2 for x in xs) / (n - 1) / n), n


def recall(pred, actual):
    a = set(actual)
    return len(a.intersection(pred)) / len(a) if a else 0.0


def report(title, items, k):
    print(f"\n### {title}: {len(items)} predictions")
    new_items = [i for i in items if set(i["actual"]) - set(i["repeat_previous"]["ids"])]
    print(f"  ({len(new_items)} of them have at least one new concept)")
    print(f"  {'predictor':<16} {'similarity':>18} {f'recall@{k}':>18} {f'new-concept recall@{k}':>24} {'minus repeat-previous':>26}")
    for p in PREDICTORS:
        ids_key = "repeat_previous_top10" if p == "repeat_previous" else p
        sim = mean_se([i[p]["sim"] for i in items])
        rec = mean_se([recall(i[ids_key]["ids"][:k], i["actual"]) for i in items])
        new = mean_se([recall(i[ids_key]["ids"][:k], set(i["actual"]) - set(i["repeat_previous"]["ids"])) for i in new_items])
        d = mean_se([i[p]["sim"] - i["repeat_previous"]["sim"] for i in items])
        dtxt = "" if p == "repeat_previous" else f"{d[0]:+.4f} ± {d[1]:.4f} ({d[0] / d[1] if d[1] else float('nan'):+.1f} SE)"
        print(f"  {p:<16} {sim[0]:>9.4f} ± {sim[1]:.4f} {rec[0]:>9.4f} ± {rec[1]:.4f} {new[0]:>15.4f} ± {new[1]:.4f} {dtxt:>26}")
    print("  (± is one standard error)")


def score(cmd):
    res = subprocess.run(cmd, capture_output=True, text=True)
    if res.returncode != 0:
        sys.stderr.write(res.stderr)
        raise SystemExit("scoring failed")
    for line in res.stderr.strip().splitlines():
        print("  " + line)
    return [json.loads(line) for line in res.stdout.splitlines() if line.strip()]


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--scratch", required=True)
    ap.add_argument("--seed", required=True)
    ap.add_argument("--wonder", default=os.path.join(ROOT, "target/release/wonder"))
    ap.add_argument("--concepts", default="conceptnet.hdc")
    ap.add_argument("--train-data", default="wonder_data")
    ap.add_argument("--top-k", type=int, default=10)
    args = ap.parse_args()
    common = ["--concepts", args.concepts, "--top-k", str(args.top_k), "--seed", str(args.seed)]
    print(f"extra report, seed {args.seed}")
    items = score([args.wonder, "anticheat-score", "--model-data", args.train_data,
                   "--test-encoded", os.path.join(args.scratch, "pool_data", "encoded")] + common)
    report("Pool books (trained model)", items, args.top_k)
    lang = os.path.join(args.scratch, "language")
    items = score([args.wonder, "anticheat-score", "--train-encoded", os.path.join(lang, "train"),
                   "--test-encoded", os.path.join(lang, "test")] + common)
    report("Made-up language", items, args.top_k)


if __name__ == "__main__":
    main()
