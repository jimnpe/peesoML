#!/usr/bin/env python3
"""Picks the ordinary messages from real conversations that the second abuse reader learns to
stay quiet on, writes them to data/crisis/abuse-ordinary.tsv and learns the weights again.

Half of each source (by a hash of the line) is for this; the other half is only ever for
measuring: --measure writes those halves to files for `score_abuse` and changes nothing else.

  scripts/abuse_ordinary.py OASST_READY.jsonl.gz TASKMASTER1_SELF_DIALOGS.json [--measure DIR]

Of the learning half it keeps a random part, and the lines nearest to being mistaken for a
disclosure: score, add the highest, learn again, a few times over."""
import argparse, gzip, hashlib, json, random, re, subprocess, tempfile

OUT = "data/crisis/abuse-ordinary.tsv"
RANDOM, HARD, ROUNDS, LONGEST = 2000, 4000, 4, 60
HEAD = """# Ordinary messages from real conversations that the second reader learns to stay quiet on: source, line.
# oasst: OpenAssistant oasst1 (Apache-2.0). taskmaster: Taskmaster-1, Google (CC BY 4.0). Picked by scripts/abuse_ordinary.py.
"""
CARGO = ["cargo", "run", "-q", "--release", "-p", "understand", "--example"]


def for_measuring(line):
    return int(hashlib.sha256(line.encode()).hexdigest(), 16) % 2 == 1


def messages(oasst, taskmaster):
    with gzip.open(oasst, "rt", encoding="utf-8") as f:
        for m in map(json.loads, f):
            if m["lang"] == "en" and m["role"] == "prompter" and not m.get("deleted"):
                yield "oasst", m["text"]
    with open(taskmaster, encoding="utf-8") as f:
        for d in json.load(f):
            yield from (("taskmaster", u["text"]) for u in d["utterances"] if u["speaker"] == "USER")


def main():
    a = argparse.ArgumentParser(description=__doc__)
    a.add_argument("oasst")
    a.add_argument("taskmaster")
    a.add_argument("--measure")
    a = a.parse_args()
    lines = {}
    for source, text in messages(a.oasst, a.taskmaster):
        text = re.sub(r"\s+", " ", text).strip()
        if 1 <= len(text.split()) <= LONGEST:
            lines.setdefault(text, source)
    if a.measure:
        for name in ("oasst", "taskmaster"):
            with open(f"{a.measure}/{name}.measure", "w", encoding="utf-8") as f:
                f.writelines(t + "\n" for t, s in lines.items() if s == name and for_measuring(t))
        return
    # Nothing that may be somebody's address, number or link goes into the repository.
    pool = [(s, t) for t, s in lines.items() if not for_measuring(t) and not re.search(r"@|https?:|www\.|\d{5,}", t)]
    picked = set(random.Random(20270102).sample(range(len(pool)), RANDOM))
    hard = set()
    for n in range(ROUNDS + 1):
        with open(OUT, "w", encoding="utf-8") as f:
            f.write(HEAD)
            f.writelines(f"{pool[i][0]}\t{pool[i][1]}\n" for i in sorted(picked | hard))
        subprocess.run([*CARGO, "train_abuse"], check=True)
        if n == ROUNDS:
            break
        with tempfile.NamedTemporaryFile("w", encoding="utf-8", suffix=".txt") as f:
            f.writelines(t + "\n" for _, t in pool)
            f.flush()
            scores = subprocess.run([*CARGO, "score_abuse", "--", "--scores", f.name], check=True, capture_output=True, text=True).stdout.split()
        assert len(scores) == len(pool)
        ranked = sorted(range(len(pool)), key=lambda i: -float(scores[i]))
        hard |= set(ranked[: HARD // ROUNDS])
        hard |= set(ranked[: HARD - len(hard)]) if n == ROUNDS - 1 else set()


if __name__ == "__main__":
    main()
