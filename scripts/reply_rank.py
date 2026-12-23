#!/usr/bin/env python3
"""What people rate as helpful in a reply, learnt from HelpSteer2 (CC BY 4.0), for ranking
candidate lines.

    reply_rank.py --train train.jsonl.gz --check validation.jsonl.gz [--max-words 60] > rank.json

Only the human helpfulness ratings (0 to 4) are kept, as one weight per plain feature of a reply
(length, questions, exclamation marks and so on). No reply text is kept. The check part is never
trained on: the rank correlation there says whether the ranking is worth anything."""
import argparse
import gzip
import json
import math
import re

NAMES = ["log words", "words per sentence", "question", "exclamation", "says I", "says you", "short form", "sorry", "digit", "long words"]


def features(text):
    w = re.findall(r"[a-z']+", text.lower())
    n = max(len(w), 1)
    ends = max(len(re.findall(r"[.!?](?:\s|$)", text)), 1)
    has = lambda *xs: float(any(x in w for x in xs))
    return [math.log(n), n / ends, float("?" in text), float("!" in text), has("i", "i'm", "i'll", "i've"), has("you", "your", "you're"),
            float(any("'" in x for x in w)), has("sorry", "apologize", "unfortunately"), float(bool(re.search(r"\d", text))), sum(len(x) > 7 for x in w) / n]


def ranks(xs):
    order, out, i = sorted(range(len(xs)), key=xs.__getitem__), [0.0] * len(xs), 0
    while i < len(order):
        j = i
        while j + 1 < len(order) and xs[order[j + 1]] == xs[order[i]]:
            j += 1
        for k in order[i:j + 1]:
            out[k] = (i + j) / 2
        i = j + 1
    return out


def pearson(a, b):
    ma, mb = sum(a) / len(a), sum(b) / len(b)
    sa, sb = math.sqrt(sum((x - ma) ** 2 for x in a)), math.sqrt(sum((x - mb) ** 2 for x in b))
    return sum((x - ma) * (y - mb) for x, y in zip(a, b)) / (sa * sb) if sa and sb else 0.0


def solve(rows, ys, ridge=1.0):
    """Ridge regression by Gaussian elimination."""
    n = len(rows[0])
    m = [[sum(r[i] * r[j] for r in rows) + ridge * (i == j) for j in range(n)] + [sum(r[i] * y for r, y in zip(rows, ys))] for i in range(n)]
    for i in range(n):
        p = max(range(i, n), key=lambda k: abs(m[k][i]))
        m[i], m[p] = m[p], m[i]
        for k in range(n):
            if k != i:
                f = m[k][i] / m[i][i]
                m[k] = [a - f * b for a, b in zip(m[k], m[i])]
    return [m[i][n] / m[i][i] for i in range(n)]


def score(rank, text):
    return sum(w * (x - m) / s for w, x, m, s in zip(rank["weights"], features(text), rank["mean"], rank["sd"]))


def load(path, most):
    rows = (json.loads(line) for line in gzip.open(path, "rt", encoding="utf-8"))
    return [(features(r["response"]), r["helpfulness"], r["response"]) for r in rows if len(r["response"].split()) <= most]


def main():
    p = argparse.ArgumentParser()
    p.add_argument("--train", required=True)
    p.add_argument("--check", required=True)
    p.add_argument("--max-words", type=int, default=60, help="only replies this short: the candidates are short lines")
    a = p.parse_args()
    train, check = load(a.train, a.max_words), load(a.check, a.max_words)
    cols = list(zip(*(f for f, _, _ in train)))
    mean = [sum(c) / len(c) for c in cols]
    sd = [math.sqrt(sum((x - m) ** 2 for x in c) / len(c)) or 1.0 for c, m in zip(cols, mean)]
    mid = sum(y for _, y, _ in train) / len(train)
    weights = solve([[(x - m) / s for x, m, s in zip(f, mean, sd)] for f, _, _ in train], [y - mid for _, y, _ in train])
    out = {"names": NAMES, "weights": [round(w, 4) for w in weights], "mean": mean, "sd": sd, "train": len(train), "check": len(check)}
    human = ranks([y for _, y, _ in check])
    out["spearman"] = round(pearson(ranks([score(out, t) for _, _, t in check]), human), 3)
    out["spearman_length_only"] = round(pearson(ranks([f[0] for f, _, _ in check]), human), 3)
    print(json.dumps(out, indent=1))


if __name__ == "__main__":
    main()
