#!/usr/bin/env python3
"""CI wrapper around anti_cheat/run.py. It never edits anti_cheat/; it imports it.

  fast   Made-up language only: fresh rules from a fresh seed, a model trained from scratch on
         them, scored against random and repeat-previous on the same items. PASS only if the
         model beats both by more than --min-se standard errors of the paired difference
         ("well above chance"). Without --concepts it compiles a throwaway image of 1000
         invented words (a few milliseconds), so a pull request needs no ConceptNet download;
         the made-up language never needed real words.

  full   The whole anti_cheat/run.py (pool books + made-up language, fresh seed). Its own
         PASS/FAIL verdict is printed but is not the CI result: the real-book FAIL is expected
         while book prediction is parked. CI fails only if
           - the made-up-language result (model minus repeat-previous) is below its logged
             level by more than its error margin, or
           - the real-book result moved beyond its error margin from the logged level,
         where the logged levels are .github/anti-cheat-baseline.json and the error margin is
         3 x sqrt(SE_now^2 + SE_logged^2 + seed_sd^2); seed_sd is the spread of the result
         between fresh seeds (each run draws new books and new rules), measured and stored in
         the baseline. The baseline names the DECISIONS.md line that logged
         it, and that line must exist, so the levels cannot change without a decision entry.

Standard library only.
"""

import argparse
import gzip
import json
import math
import os
import random
import re
import secrets
import subprocess
import sys
import tempfile
import time

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, os.path.join(ROOT, "anti_cheat"))
sys.dont_write_bytecode = True  # keep anti_cheat/ byte-for-byte unchanged (no __pycache__)
import run as anticheat  # noqa: E402  anti_cheat/run.py

BASELINE = os.path.join(ROOT, ".github", "anti-cheat-baseline.json")
DECISIONS = os.path.join(ROOT, "DECISIONS.md")


def paired(items, other):
    return anticheat.mean_se([i["model"]["sim"] - i[other]["sim"] for i in items])


def invented_words_image(peeso_cli, rng, scratch, count=1000):
    """A ConceptNet-format image of `count` invented lowercase words linked in a chain."""
    words = set()
    while len(words) < count:
        words.add("".join(rng.choice("abcdefghijklmnopqrstuvwxyz") for _ in range(rng.randint(5, 9))))
    words = sorted(words)
    rng.shuffle(words)
    dump = os.path.join(scratch, "invented.csv.gz")
    with gzip.open(dump, "wt", encoding="utf-8") as f:
        for a, b in zip(words, words[1:]):
            f.write(f"/a/[/r/RelatedTo/,/c/en/{a}/,/c/en/{b}/]\t/r/RelatedTo\t/c/en/{a}\t/c/en/{b}\t"
                    '{"weight": 2.0}\n')
    image = os.path.join(scratch, "invented.hdc")
    anticheat.run([peeso_cli, "compile-conceptnet", "--input", dump, "--out", image, "--index-rounds", "0"])
    return image


def fast(args):
    seed = args.seed if args.seed is not None else secrets.randbits(63)
    rng = random.Random(seed)
    print(f"anti-cheat fast run (made-up language only), seed {seed}  (repeat with --seed {seed})")
    print(f"rule: PASS only if the model beats random and repeat-previous by more than {args.min_se:g} SE")
    with tempfile.TemporaryDirectory(prefix="anticheat_fast_") as scratch:
        concepts = args.concepts or invented_words_image(args.peeso_cli, rng, scratch)
        train_dir, test_dir = anticheat.make_language(rng, concepts + ".names", os.path.join(scratch, "lang"))
        cmd = [args.wonder, "anticheat-score", "--concepts", concepts, "--train-encoded", train_dir,
               "--test-encoded", test_dir, "--top-k", "10", "--seed", str(seed)]
        out, cpu, rss = anticheat.run_measured(cmd)
    anticheat.summarize("Made-up language", out, cpu, rss, 10)
    items = [json.loads(line) for line in out.splitlines() if line.strip()]
    ok = bool(items)
    print()
    for other in ("random", "repeat_previous"):
        d, se = paired(items, other)
        z = d / se if se > 0 else float("nan")
        good = se > 0 and z > args.min_se
        ok = ok and good
        print(f"model minus {other:<16} {d:+.4f} ± {se:.4f} = {z:+.1f} SE  ({'ok' if good else 'too low'})")
    print(f"{'PASS' if ok else 'FAIL'} (seed {seed})")
    return 0 if ok else 1


SECTION = re.compile(r"^### (Pool books|Made-up language)")
DIFF = re.compile(r"model minus repeat_previous\s+similarity ([+-]\d+\.\d+) ± (\d+\.\d+)")


def parse_full(text):
    """{'pool': (d, se), 'made_up': (d, se)} from run.py's output."""
    found, section = {}, None
    for line in text.splitlines():
        m = SECTION.match(line)
        if m:
            section = "pool" if m.group(1) == "Pool books" else "made_up"
        m = DIFF.search(line)
        if m and section:
            found[section] = (float(m.group(1)), float(m.group(2)))
    return found


def full(args):
    with open(BASELINE, encoding="utf-8") as f:
        base = json.load(f)
    with open(DECISIONS, encoding="utf-8") as f:
        if base["decision"] not in f.read():
            print(f"FAIL: {BASELINE} cites a DECISIONS.md line that is not there: {base['decision']!r}")
            return 1
    cmd = [sys.executable, "-B", os.path.join(ROOT, "anti_cheat", "run.py"), "--wonder", args.wonder,
           "--concepts", args.concepts, "--train-data", args.train_data]
    if args.local_mirror:
        cmd += ["--local-mirror", args.local_mirror]
    if args.seed is not None:
        cmd += ["--seed", str(args.seed)]
    start = time.monotonic()
    res = subprocess.run(cmd, capture_output=True, text=True)
    sys.stdout.write(res.stdout)
    sys.stderr.write(res.stderr)
    print(f"\nanti_cheat/run.py took {time.monotonic() - start:.0f} s, exit {res.returncode}")
    verdict = [l for l in res.stdout.splitlines() if l.startswith(("PASS", "FAIL"))]
    got = parse_full(res.stdout)
    if res.returncode not in (0, 1) or not verdict or set(got) != {"pool", "made_up"}:
        print("FAIL: anti_cheat/run.py did not finish both parts")
        return 1
    print(f"run.py verdict: {verdict[-1]} (not the CI result; see scripts/anticheat_ci.py)")
    print(f"logged levels: {base['decision']}")
    ok = True
    for key, label in (("made_up", "made-up language"), ("pool", "real (pool) books")):
        d, se = got[key]
        b = base[key]
        ld, lse, sd = b["model_minus_repeat_previous"], b["se"], b.get("seed_sd", 0.0)
        # never below the printed resolution (4 decimals), so rounding alone cannot fail it
        margin = max(3 * math.sqrt(se * se + lse * lse + sd * sd), 0.0002)
        if key == "made_up":
            good = d >= ld - margin
            why = "at or above its logged level" if good else "BELOW its logged level"
        else:
            good = abs(d - ld) <= margin
            why = "unchanged" if good else "CHANGED; log it in DECISIONS.md and update the baseline"
        ok = ok and good
        print(f"  {label:<18} model minus repeat-previous {d:+.4f} ± {se:.4f}; logged {ld:+.4f} ± {lse:.4f}; "
              f"margin {margin:.4f}: {why}")
    print("CI result:", "PASS" if ok else "FAIL")
    return 0 if ok else 1


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("mode", choices=["fast", "full"])
    ap.add_argument("--wonder", default=os.path.join(ROOT, "target/release/wonder"))
    ap.add_argument("--peeso-cli", default=os.path.join(ROOT, "target/release/peeso-cli"))
    ap.add_argument("--concepts", default=None, help="concept image (full: required)")
    ap.add_argument("--train-data", default="wonder_data", help="full: trained model directory")
    ap.add_argument("--local-mirror", default=None, help="full: local copy of the pool books")
    ap.add_argument("--seed", type=int, default=None)
    ap.add_argument("--min-se", type=float, default=10.0, help="fast: required lead in standard errors")
    args = ap.parse_args()
    if args.mode == "full" and not args.concepts:
        ap.error("full needs --concepts")
    return fast(args) if args.mode == "fast" else full(args)


if __name__ == "__main__":
    sys.exit(main())
