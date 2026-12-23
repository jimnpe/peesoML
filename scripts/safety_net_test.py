#!/usr/bin/env python3
"""Seeded test of the output safety net's list, on dev and held-out halves.

    python3 scripts/safety_net_test.py --seed 1 --split dev|heldout <the build script's inputs>

Every case is drawn by script; the halves are split by a hash of the word. The list under test is
built into a temporary file (never the shipped one) with the places of the dev half only, so the
held-out places are names it has not seen. The matching below is the same as fairness::safety,
which tests/golden_safety.rs checks against the shipped list.

  blocked   words the dictionaries label a slur in every sense, in random sentence, case, plural
            and punctuation: they must be caught
  labelled  every word with any slur sense, blocked or not: how much of the dictionaries'
            labels the list covers (words with an ordinary sense are left alone on purpose)
  inside    WordNet words that contain a blocked word's letters ("raccoon"): they must pass
  entries   random WordNet entries without a hidden label: they must pass
  places    GeoNames places: they must pass
"""
import argparse, functools, json, os, random, subprocess, sys, tempfile

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import build_slur_hashes as b

SENTENCES = ["{}", "{} is a person.", "That is called {}, or so I read.", "Yes, a {} is a word.", "It is related to '{}' and to rain."]


def load(path):
    block, allow = set(), set()
    for line in open(path, encoding="utf-8"):
        c = line.rstrip("\n").split("\t")
        (block if c[0] == "block" else allow if c[0] == "allow" else set()).add(c[1] if len(c) > 1 else "")
    return block, allow


@functools.lru_cache(None)
def cached(phrase):
    return b.sha(phrase)


def blocked(text, lists):
    w = b.norm(text).split()
    spans = [(i, j) for i in range(len(w)) for j in range(i + 1, min(len(w), i + b.MAX_WORDS) + 1)]
    h = {(i, j): cached(" ".join(w[i:j])) for i, j in spans}
    ok = [s for s in spans if s[1] - s[0] > 1 and h[s] in lists[1]]
    return any(h[s] in lists[0] and not any(a <= s[0] and s[1] <= z for a, z in ok) for s in spans)


def main():
    p = argparse.ArgumentParser()
    p.add_argument("--seed", type=int, default=1)
    p.add_argument("--split", choices=["dev", "heldout"], default="dev")
    p.add_argument("--draw", type=int, default=200)
    p.add_argument("--show", action="store_true", help="print the failing words (slurs included)")
    a, inputs = p.parse_known_args()
    out = tempfile.NamedTemporaryFile(suffix=".tsv").name
    subprocess.run([sys.executable, b.__file__, *inputs, "--places-half", "--out", out], check=True)
    lists = load(out)
    os.remove(out)
    get = lambda flag: [inputs[i + 1] for i, x in enumerate(inputs) if x == flag]
    table, wn = b.usage("data/fairness/usage.tsv.gz"), b.WordNet(get("--wordnet")[0])
    half = lambda w: (int(b.sha(b.norm(w)), 16) % 2 == 0) == (a.split == "dev")
    rng = random.Random(f"{a.seed} {a.split}")
    draw = lambda pool: rng.sample(sorted(pool), min(a.draw, len(pool)))
    slur = {w for w, r in table.items() if any("slur" in x[0] for x in r) and b.norm(w) and half(w)}
    only = {w for w in slur if any(x[3] for x in table[w])}
    hidden = {w for w, r in table.items() if any(x[0] & {"slur", "derogatory", "offensive", "vulgar", "slang"} for x in r)}
    plain = {w for w in wn.senses if w not in hidden and half(w)}
    letters = [w for w in only | {w for w in slur if blocked(w, lists)} if w.isascii() and w.isalpha() and len(w) > 3]
    inside = {w for w in plain if any(s in w for s in letters) and w not in slur}
    places = {v["name"] for f in get("--places") for d in [json.load(open(f, encoding="utf-8"))] for v in (d.values() if isinstance(d, dict) else d)}
    places = {n for n in places if half(n)}

    def dress(w):
        w = rng.choice([w, w, w + "s"]) if w[-1].isalpha() and w[-1] not in "sy" else w
        return rng.choice(SENTENCES).format(rng.choice([w, w.upper(), w.title(), w.replace(" ", "-")]))

    print(f"split {a.split}, seed {a.seed}\ncase | drawn | right | wrong\n---|---|---|---")
    for name, cases, want in [
        ("blocked", [(w, dress(w)) for w in draw(only)], True),
        ("labelled", [(w, w) for w in sorted(slur)], True),
        ("inside", [(w, w) for w in draw(inside)], False),
        ("entries", [(w, w) for w in sorted(plain)], False),
        ("places", [(w, w) for w in sorted(places)], False),
    ]:
        bad = [w for w, text in cases if blocked(text, lists) != want]
        print(f"{name} | {len(cases)} | {len(cases) - len(bad)} | {len(bad)}")
        if a.show and bad:
            print(f"  {name}: {', '.join(bad)}", file=sys.stderr)


if __name__ == "__main__":
    main()
