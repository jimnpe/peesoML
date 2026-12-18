#!/usr/bin/env python3
"""Anti-cheat test for wonder's next-paragraph prediction.

Every run draws a fresh seed (printed, so a run can be repeated with --seed) and:

  1. picks a random handful of books from anti_cheat/pool.txt, books peesoML never trains on,
     fetches them from the official mirror into a scratch directory, and encodes them;
  2. builds a made-up "language" from random rules (topics of random concepts and a random
     topic-to-topic successor rule) and writes training and test books in it;
  3. scores the model and three baselines (random concepts, most-frequent concepts,
     repeat-previous-paragraph) on the same items, reporting recall@K, similarity,
     standard errors, CPU time and peak memory;
  4. prints SHA-256 of every file in anti_cheat/ and one final PASS or FAIL line.

PASS only if the model beats repeat-previous on similarity by more than two standard errors
of the paired difference, on the pool books AND on the made-up language.

Standard library only. Nothing here writes to the training data directory or any model file.
"""

import argparse
import hashlib
import json
import math
import os
import random
import secrets
import shutil
import struct
import subprocess
import sys
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)
PREDICTORS = ["model", "random", "most_frequent", "repeat_previous"]


def read_pool():
    ids = []
    with open(os.path.join(HERE, "pool.txt"), encoding="utf-8") as f:
        for line in f:
            line = line.split("#", 1)[0].strip()
            if line:
                ids.append(int(line))
    return ids


def trained_ids(train_data):
    """Book ids the training directory has fetched or encoded."""
    ids = set()
    manifest = os.path.join(train_data, "manifest.tsv")
    if os.path.exists(manifest):
        with open(manifest, encoding="utf-8") as f:
            for line in f:
                if line[:1].isdigit():
                    ids.add(int(line.split("\t", 1)[0]))
    enc = os.path.join(train_data, "encoded")
    if os.path.isdir(enc):
        for name in os.listdir(enc):
            if name.endswith(".wenc") and name[:-5].isdigit():
                ids.add(int(name[:-5]))
    return ids


def run_measured(cmd):
    """Runs cmd, returns (stdout, cpu seconds, peak RSS in MB)."""
    out = tempfile.TemporaryFile()
    proc = subprocess.Popen(cmd, stdout=out, stderr=subprocess.PIPE)
    err = proc.stderr.read()
    _, status, usage = os.wait4(proc.pid, 0)
    proc.returncode = os.waitstatus_to_exitcode(status)
    if proc.returncode != 0:
        sys.stderr.write(err.decode(errors="replace"))
        raise SystemExit(f"command failed ({proc.returncode}): {' '.join(cmd)}")
    out.seek(0)
    return out.read().decode(), usage.ru_utime + usage.ru_stime, usage.ru_maxrss / 1024.0


def run(cmd):
    print("  $ " + " ".join(cmd), flush=True)
    res = subprocess.run(cmd, capture_output=True, text=True)
    if res.returncode != 0:
        sys.stderr.write(res.stdout + res.stderr)
        raise SystemExit(f"command failed ({res.returncode})")
    for line in res.stdout.strip().splitlines()[-2:]:
        print("    " + line)


# ---------- the made-up language ----------

def single_word_concepts(names_path):
    words = []
    with open(names_path, encoding="utf-8") as f:
        for line in f:
            cid, _, name = line.rstrip("\n").partition("\t")
            if name.isalpha() and name.islower() and 3 <= len(name) <= 10:
                words.append((int(cid), name))
    words.sort()
    return words


def write_wenc(path, book_id, paragraphs):
    with open(path, "wb") as f:
        f.write(b"WONDENC1")
        f.write(struct.pack("<II", book_id, len(paragraphs)))
        for index, concepts in enumerate(paragraphs):
            f.write(struct.pack("<IIH", index, 0, len(concepts)))
            for cid, count in concepts:
                f.write(struct.pack("<QH", cid, count))


def make_language(rng, names_path, out_dir, topics=24, words_per_topic=6, follow=0.8,
                  train_books=80, test_books=10, paragraphs=40):
    """Random topics of random concepts, and a random successor rule between topics.

    A paragraph has 4 words of its topic and 1 random noise word. The next paragraph's topic
    is the current topic's successor with probability `follow`, otherwise a random other topic.
    Repeating the previous paragraph is therefore a poor guess; learning the rule is not.
    """
    vocab = single_word_concepts(names_path)
    chosen = rng.sample(vocab, topics * words_per_topic + 200)
    topic_words = [chosen[t * words_per_topic:(t + 1) * words_per_topic] for t in range(topics)]
    noise = chosen[topics * words_per_topic:]
    perm = list(range(topics))
    while any(perm[t] == t for t in perm):  # successor never equals the topic itself
        rng.shuffle(perm)
    successor = perm

    def book(book_id, directory):
        topic = rng.randrange(topics)
        paras = []
        for _ in range(paragraphs):
            words = rng.sample(topic_words[topic], 4) + [rng.choice(noise)]
            bag = {}
            for cid, _ in words:
                bag[cid] = bag.get(cid, 0) + 1
            paras.append(sorted(bag.items()))
            if rng.random() < follow:
                topic = successor[topic]
            else:
                topic = rng.choice([t for t in range(topics) if t != topic])
        write_wenc(os.path.join(directory, f"{book_id}.wenc"), book_id, paras)

    train_dir = os.path.join(out_dir, "train")
    test_dir = os.path.join(out_dir, "test")
    os.makedirs(train_dir)
    os.makedirs(test_dir)
    for b in range(train_books):
        book(1_000_001 + b, train_dir)
    for b in range(test_books):
        book(2_000_001 + b, test_dir)
    sample = ", ".join(name for _, name in topic_words[0][:4])
    print(f"  {topics} topics x {words_per_topic} words, follow-rule probability {follow}, "
          f"{train_books} training and {test_books} test books of {paragraphs} paragraphs "
          f"(topic 0 starts: {sample})")
    return train_dir, test_dir


# ---------- scoring ----------

def mean_se(xs):
    n = len(xs)
    if n == 0:
        return float("nan"), float("nan")
    m = sum(xs) / n
    if n < 2:
        return m, float("nan")
    var = sum((x - m) ** 2 for x in xs) / (n - 1)
    return m, math.sqrt(var / n)


def recall(pred, actual):
    a = set(actual)
    return len(a.intersection(pred)) / len(a) if a else 0.0


def summarize(title, jsonl, cpu, rss, top_k):
    items = [json.loads(line) for line in jsonl.splitlines() if line.strip()]
    print(f"\n### {title}: {len(items)} predictions, {len({i['book'] for i in items})} test books, "
          f"scoring CPU {cpu:.1f} s, peak memory {rss:.0f} MB")
    if not items:
        print("  no items")
        return False, "no items"
    # Sanity check: repeat-previous must really be the previous paragraph's concepts.
    by_key = {(i["book"], i["index"]): i for i in items}
    bad = sum(1 for i in items if (i["book"], i["previous_index"]) in by_key
              and sorted(i["repeat_previous"]["ids"]) != sorted(by_key[(i["book"], i["previous_index"])]["actual"]))
    print(f"  check: repeat-previous equals the previous paragraph on every item: {'yes' if bad == 0 else f'NO ({bad} differ)'}")
    print(f"  {'predictor':<18} {'similarity':>20} {f'recall@{top_k}':>20}")
    for p in PREDICTORS:
        sims = [i[p]["sim"] for i in items]
        # repeat-previous recall@K uses its K highest-IDF concepts, so it predicts K like the others
        ids_key = "repeat_previous_top10" if p == "repeat_previous" else p
        recs = [recall(i[ids_key]["ids"][:top_k], i["actual"]) for i in items]
        sm, sse = mean_se(sims)
        rm, rse = mean_se(recs)
        print(f"  {p:<18} {sm:>10.4f} ± {sse:.4f}   {rm:>10.4f} ± {rse:.4f}")
    print("  (± is one standard error)")
    for p in PREDICTORS[1:]:
        d, se = mean_se([i["model"]["sim"] - i[p]["sim"] for i in items])
        print(f"  model minus {p:<16} similarity {d:+.4f} ± {se:.4f} (SE), {d / se if se else float('nan'):+.1f} SE")
    d, se = mean_se([i["model"]["sim"] - i["repeat_previous"]["sim"] for i in items])
    ok = bad == 0 and se > 0 and d > 2 * se
    return ok, f"{title}: model minus repeat-previous {d:+.4f}, 2 SE = {2 * se:.4f}"


def print_hashes():
    print("\n### SHA-256 of anti_cheat/")
    for dirpath, dirnames, filenames in os.walk(HERE):
        dirnames[:] = sorted(d for d in dirnames if d != "__pycache__")
        for name in sorted(filenames):
            path = os.path.join(dirpath, name)
            with open(path, "rb") as f:
                digest = hashlib.sha256(f.read()).hexdigest()
            print(f"  {digest}  {os.path.relpath(path, ROOT)}")


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--wonder", default=os.path.join(ROOT, "target/release/wonder"))
    ap.add_argument("--concepts", default="conceptnet.hdc", help="the concept image the model was trained with")
    ap.add_argument("--train-data", default="wonder_data", help="training data dir with wonder.hdc (read only)")
    ap.add_argument("--books", type=int, default=5, help="pool books per run")
    ap.add_argument("--seed", type=int, default=None, help="repeat an earlier run (default: fresh random seed)")
    ap.add_argument("--top-k", type=int, default=10)
    ap.add_argument("--mirror", default=None)
    ap.add_argument("--local-mirror", default=None)
    ap.add_argument("--keep", action="store_true", help="keep the scratch directory")
    args = ap.parse_args()

    seed = args.seed if args.seed is not None else secrets.randbits(63)
    rng = random.Random(seed)
    print(f"anti-cheat run, seed {seed}  (repeat with --seed {seed})")
    print("rule: PASS only if the model beats repeat-previous on similarity by more than 2 standard "
          "errors, on the pool books and on the made-up language")

    pool = read_pool()
    if len(pool) < 40:
        raise SystemExit(f"pool has {len(pool)} books, needs at least 40")
    leaked = sorted(trained_ids(args.train_data).intersection(pool))
    if leaked:
        print(f"FAIL: pool books found in the training data: {leaked}")
        raise SystemExit(1)
    print(f"pool: {len(pool)} books, none in {args.train_data}")
    for path in (args.wonder, args.concepts, os.path.join(args.train_data, "wonder.hdc")):
        if not os.path.exists(path):
            raise SystemExit(f"missing {path}")

    scratch = tempfile.mkdtemp(prefix="wonder_anticheat_")
    results = []
    try:
        # 1. pool books
        order = pool[:]
        rng.shuffle(order)
        data = os.path.join(scratch, "pool_data")
        shutil.copytree(os.path.join(args.train_data, "catalog"), os.path.join(data, "catalog"))
        print(f"\n## Pool books (want {args.books}, drawn in random order)")
        fetch = [args.wonder, "anticheat-fetch", "--data-dir", data, "--want", str(args.books),
                 "--ids", ",".join(map(str, order))]
        if args.mirror:
            fetch += ["--mirror", args.mirror]
        if args.local_mirror:
            fetch += ["--local-mirror", args.local_mirror]
        run(fetch)
        run([args.wonder, "encode", "--data-dir", data, "--concepts", args.concepts])
        enc = os.path.join(data, "encoded")
        got = sorted(int(n[:-5]) for n in os.listdir(enc) if n.endswith(".wenc")) if os.path.isdir(enc) else []
        print(f"  test books: {got}")
        common = ["--concepts", args.concepts, "--top-k", str(args.top_k), "--seed", str(seed)]
        out, cpu, rss = run_measured([args.wonder, "anticheat-score", "--model-data", args.train_data,
                                      "--test-encoded", enc] + common)
        results.append(summarize("Pool books (trained model)", out, cpu, rss, args.top_k))

        # 2. made-up language
        print("\n## Made-up language (fresh rules this run; model trained from scratch on it)")
        lang = os.path.join(scratch, "language")
        train_dir, test_dir = make_language(rng, args.concepts + ".names", lang)
        out, cpu, rss = run_measured([args.wonder, "anticheat-score", "--train-encoded", train_dir,
                                      "--test-encoded", test_dir] + common)
        results.append(summarize("Made-up language", out, cpu, rss, args.top_k))
    finally:
        if args.keep:
            print(f"\nscratch kept at {scratch}")
        else:
            shutil.rmtree(scratch, ignore_errors=True)

    print_hashes()
    print()
    for _, line in results:
        print(line)
    verdict = "PASS" if results and all(ok for ok, _ in results) else "FAIL"
    print(f"{verdict} (seed {seed})")
    return 0 if verdict == "PASS" else 1


if __name__ == "__main__":
    code = main()
    sys.exit(code)
