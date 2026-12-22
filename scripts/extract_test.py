#!/usr/bin/env python3
"""Scores the extractors (crate `understand`: number, amount, when) on Duckling's own English
example lists (BSD 3-Clause, read from a checkout, not copied here).

    extract_test.py --duckling <checkout> --bin <the crate's `extract` example> --seed N --split dev|heldout [--show]

Outcomes: correct, missed (nothing found), wrong (another value). Examples whose value is an
interval or a holiday are left out: this stage doesn't read them. The negative examples must
find nothing. Examples are split into halves with the seed; rules were written on the dev half."""
import argparse
import os
import random
import re
import subprocess

UNITS = {"Second": 1, "Minute": 60, "Hour": 3600, "Day": 86400, "Week": 7 * 86400}


def examples(path):
    """(value expression, [texts]) of each `examples (...) [...]` in a corpus file."""
    text = re.sub(r"--.*", "", open(path, encoding="utf-8").read())
    text = text[text.index("allExamples ="):]
    for block in re.split(r"\bexamples\s*\(", text)[1:]:
        depth, end = 1, 0
        for end, c in enumerate(block):
            depth += (c == "(") - (c == ")")
            if not depth:
                break
        body = block[end + 1:]
        body = body[:body.rindex("]")] if "]" in body else body
        yield " ".join(block[:end].split()), [t.replace('\\"', '"') for t in re.findall(r'"((?:[^"\\]|\\.)*)"', body)]


def negatives(path):
    text = open(path, encoding="utf-8").read()
    if "negativeCorpus =" not in text:
        return []
    part = text[text.index("negativeCorpus ="):]
    return [t.replace('\\"', '"') for t in re.findall(r'"((?:[^"\\]|\\.)*)"', part[part.index("["):part.index("]")])]


def want(dim, value):
    if dim == "number":
        n = value.replace("NumeralValue", "").strip(" ()")
        return f"{float(n)!r}"
    if dim == "duration":
        _, n, grain = value.split()
        if grain in UNITS:
            return f"{int(n) * UNITS[grain]}s"
        return f"{int(n) * {'Month': 1, 'Quarter': 3, 'Year': 12}[grain]}mo"
    if dim == "when":
        m = re.match(r"datetime \((-?\d+), ?(\d+), ?(\d+), ?(\d+), ?(\d+), ?(\d+)\) (\w+)$", value)
        if not m or m[7] == "Quarter":
            return None
        y, mo, d, h, mi, s = map(int, m.groups()[:6])
        day = f"{y:04}-{mo:02}-{d:02}"
        return {"Year": f"{y:04}", "Month": f"{y:04}-{mo:02}", "Week": f"week {day}", "Day": day}.get(m[7], f"{day} {h:02}:{mi:02}:{s:02}")
    m = re.match(r"simple (\w+) ([\d.]+)", value)
    return f"{m[1]} {float(m[2])!r}" if m else None


GRAMS = {"Kilogram": 1000, "Milligram": 0.001}  # Duckling turns these into grams


def same(got, want):
    """Equal, with numbers compared as numbers. Duckling gives "in 7 days" to the hour (04:00
    in its examples, the hour of asking); the day alone counts as the same."""
    if got == want or want == got + " 04:00:00":
        return True
    if want.startswith("Gram ") and got.split()[0] in GRAMS:
        got = f"Gram {float(got.split()[1]) * GRAMS[got.split()[0]]}"
    g, w = got.replace("Metre", "M", 1).split() if got.startswith("Metre") and want.startswith("M ") else got.split(), want.split()
    try:
        return len(g) == len(w) and g[:-1] == w[:-1] and abs(float(g[-1]) - float(w[-1])) <= 1e-6 * abs(float(w[-1]))
    except ValueError:
        return False


FILES = [("number", "Numeral"), ("duration", "Duration"), ("when", "Time"), ("unit", "Distance"), ("unit", "Volume"), ("unit", "Quantity"), ("unit", "Temperature")]


def main():
    p = argparse.ArgumentParser()
    p.add_argument("--duckling", required=True)
    p.add_argument("--bin", required=True)
    p.add_argument("--seed", required=True)
    p.add_argument("--split", choices=["dev", "heldout"], required=True)
    p.add_argument("--show", action="store_true")
    a = p.parse_args()
    items = set()
    for dim, name in FILES:
        path = os.path.join(a.duckling, "Duckling", name, "EN", "Corpus.hs")
        for value, texts in examples(path):
            w = want(dim, value)
            items |= {(dim, name, t, w) for t in texts if w}
        items |= {(dim, name + " negatives", t, "-") for t in negatives(path)}
    items = sorted(items)
    random.Random(a.seed).shuffle(items)
    mid = (len(items) + 1) // 2
    items = sorted(items[:mid] if a.split == "dev" else items[mid:])
    got = subprocess.run([a.bin], input="".join(f"{d}\t{t}\n" for d, _, t, _ in items), capture_output=True, text=True, check=True).stdout.splitlines()
    assert len(got) == len(items)
    table = {}
    for (_, name, text, w), g in zip(items, got):
        o = "correct" if same(g, w) else "missed" if g == "-" else "wrong"
        table.setdefault(name, dict.fromkeys(["correct", "missed", "wrong"], 0))[o] += 1
        if a.show and o != "correct":
            print(f"{o}\t{name}\t{text}\twant {w}\tgot {g}")
    print(f"split {a.split}, seed {a.seed}\n\n| examples | correct | missed | wrong | of |\n|---|---|---|---|---|")
    table["all"] = {k: sum(c[k] for c in table.values()) for k in ("correct", "missed", "wrong")}
    for name, c in table.items():
        print(f"| {name} | {c['correct']} | {c['missed']} | {c['wrong']} | {sum(c.values())} |")


main()
