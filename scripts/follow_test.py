#!/usr/bin/env python3
"""Follow-up questions: drawn by a seed, answered, and scored without anyone judging a reply.

    follow_test.py draw --almanac world.almanac [--qrecc qrecc_test.json] --seed N [--n 400] --out DIR
    follow_test.py score --full DIR/drawn.full.replies --got DIR/drawn.replies --kinds DIR/drawn.kinds [--show KIND]

A follow-up is right when its reply is the reply to the full question ("when was she born?" and
"when was Ada Blick born?"), so each drawn conversation comes with that full question. Two sorts:

- `drawn`: conversations about items of the almanac, some with small talk or another topic in
  between, some where a word fits two things or nothing (then the reply must ask which one).
- `real`: people's own follow-ups with the full question another person wrote for them, from
  QReCC (CC BY 3.0 on its card, CC BY-SA 3.0 in its paper; read from a download, never kept here).

Replies come from `cargo run --release -p answer --example fresh_lines`, which takes the earlier
lines of a conversation before the last one, with tabs between them.
"""
import argparse
import collections
import json
import pathlib
import random
import re

FIRST = {
    "born": ["when was {x} born?", "what year was {x} born?", "do you know when {x} was born?"],
    "died": ["when did {x} die?", "what year did {x} die?"],
    "born_in": ["where was {x} born?"],
    "founded": ["when was {x} founded?", "when was {x} created?"],
    "founder": ["who founded {x}?", "who is the founder of {x}?"],
    "author": ["who wrote {x}?", "who is the author of {x}?"],
    "wrote": ["what did {x} write?", "what books did {x} write?"],
    "capital": ["what is the capital of {x}?", "what's the capital of {x}?"],
    "people": ["how many people live in {x}?", "what is the population of {x}?"],
    "in": ["where is {x}?", "what country is {x} in?"],
}
PERSON = {
    "born": ["when was {s} born?", "and when was {s} born?", "what is {o} birthday?", "ok, what year was {s} born?"],
    "died": ["when did {s} die?", "and when did {s} die?", "what year did {s} die"],
    "born_in": ["where was {s} born?", "where was {s} born though?", "what city was {s} born in?"],
    "wrote": ["what did {s} write?", "what books did {s} write?"],
}
THING = {
    "founded": ["when was it founded?", "when was it created?", "and when was it founded?"],
    "founder": ["who founded it?", "who created it?", "who is its founder?"],
    "author": ["who wrote it?", "who is the author of it?", "who was it written by?"],
    "capital": ["what is its capital?", "what's the capital?", "and its capital?", "what is the capital of it?"],
    "people": ["how many people live there?", "what is its population?", "what's the population?", "how many people live in it?"],
    "in": ["where is it?", "and where is it located?", "what country is it in?"],
}
TALK = ["thanks", "ok", "interesting", "oh nice", "wow", "cool, thanks"]
ABOUT = ["what about {y}?", "how about {y}?", "and {y}?", "and what about {y}?"]
OTHER = ["what is 12 times 7?", "what day is it?"]
SHORT = {"born": ("born_in", ["and where?", "where?"]), "born_in": ("born", ["and when?", "when?"]), "founder": ("founded", ["and when?", "when?"]), "founded": ("founder", ["by who?", "and by whom?"])}


def items(path, least):
    """Items by name, only those that are the best known of their name."""
    best = {}
    for line in open(path, encoding="utf-8"):
        c = line.rstrip("\n").split("\t")
        if len(c) < 7 or c[1] == ">" or line.startswith("#"):
            continue
        name, links = c[4], int(c[3])
        facts = {f.split("|")[0] for f in c[7:]}
        if links >= least and links > best.get(name, (0,))[0] and re.fullmatch(r"[A-Z][A-Za-z .'-]+", name):
            best[name] = (links, facts)
    return {n: f for n, (_, f) in best.items()}


def drawn(rng, all_items, n):
    has = collections.defaultdict(list)
    for name, facts in sorted(all_items.items()):
        for f in facts:
            has[f].append(name)
    person = lambda x: "born" in all_items[x]
    say = lambda f, x: rng.choice(FIRST[f]).format(x=x)
    full = lambda f, x: FIRST[f][0].format(x=x)

    def follow(f, x):
        if person(x):
            s, o = rng.choice([("he", "his"), ("she", "her")])
            return rng.choice(PERSON[f]).format(s=s, o=o)
        return rng.choice(THING[f])

    def pick(ok=lambda fs: True):
        while True:
            f = rng.choice(sorted(FIRST))
            x = rng.choice(has[f])
            fs = sorted(all_items[x] & set(PERSON if person(x) else THING))
            if len(fs) > 1 and ok(set(fs)):
                return x, fs

    out = []
    for i in range(n):
        kind = ["plain", "talk", "switch", "longer", "swap", "short", "two", "nothing", "new"][i % 9]
        if kind == "new":
            # A whole question after another one: nothing in it leans on anything.
            a, b = rng.choice(sorted(FIRST)), rng.choice(sorted(FIRST))
            line = say(b, rng.choice(has[b]))
            out.append((kind, [say(a, rng.choice(has[a])), line], line))
            continue
        x, fs = pick()
        a, b = rng.sample(fs, 2)
        # A question answered by a name of the same sort leaves two things to mean.
        while a in ("capital", "author", "founder", "wrote"):
            x, fs = pick()
            a, b = rng.sample(fs, 2)
        if kind == "plain":
            c, q = [say(a, x)], follow(b, x)
        elif kind == "talk":
            c, q = [say(a, x), rng.choice(TALK + OTHER)], follow(b, x)
        elif kind == "switch":
            y, ys = pick()
            c, q = [say(rng.choice(ys), y), say(a, x)], follow(b, x)
        elif kind == "longer":
            c, q = [say(a, x), follow(a, x), rng.choice(TALK)], follow(b, x)
        elif kind == "swap":
            a = rng.choice(sorted(FIRST))
            x, y = rng.sample(has[a], 2)
            out.append((kind, [say(a, x), rng.choice(ABOUT).format(y=y)], full(a, y)))
            continue
        elif kind == "short":
            a = rng.choice(sorted(SHORT))
            b, words = SHORT[a]
            x = rng.choice([x for x in has[a] if b in all_items[x]])
            c, q = [say(a, x)], rng.choice(words)
        elif kind == "two":
            x = rng.choice(has["capital"])
            c, q, b = [say("capital", x)], rng.choice(["what is its population?", "how many people live there?", "where is it?"]), None
        else:
            c, q, b = [rng.choice(TALK + OTHER)], follow(b, x), None
        out.append((kind, c + [q], full(b, x) if b else "?"))
    return out


def real(rng, path, n):
    talks = collections.defaultdict(list)
    for x in json.load(open(path, encoding="utf-8")):
        talks[x["Conversation_no"]].append(x)
    line = lambda t: " ".join(t.split())
    same = lambda a, b: a.lower().rstrip("?. ") == b.lower().rstrip("?. ")
    out, alone = [], []
    for t in talks.values():
        t.sort(key=lambda x: x["Turn_no"])
        q = [(line(x["Question"]), line(x["Rewrite"])) for x in t]
        # The first question must make sense alone, or nobody could know what "he" is.
        if same(*q[0]):
            alone.append(q[0][0])
            out += [(t[0]["Conversation_source"], [a for a, _ in q[: i + 1]], q[i][1]) for i in range(1, min(len(q), 7)) if not same(*q[i])]
    # And whole questions after one from another conversation, which lean on nothing.
    new = [("new", rng.sample(alone, 2)) for _ in range(n // 4)]
    return rng.sample(out, min(n, len(out))) + [(k, c, c[1]) for k, c in new]


def write(out, name, rows):
    put = lambda end, lines: (out / f"{name}.{end}").write_text("".join(f"{x}\n" for x in lines), encoding="utf-8")
    put("kinds", [k for k, _, _ in rows])
    put("lines", ["\t".join(c) for _, c, _ in rows])
    put("full", [f for _, _, f in rows])


ASKED = re.compile(r"What do you mean by|Do you mean|Which .* do you mean|The .* of what|I'm not sure what|I haven't suggested|Did you mean")


def score(a):
    read = lambda f: re.findall(r"^> (.*)\n(.*)", open(f, encoding="utf-8").read(), re.M)
    # The reply says "created" to whoever asked "created".
    same = lambda r: re.sub(r"\b(co-)?(created|founded|established|formed|started)\b", "founded", r.lower())
    plain = lambda r: re.sub(r"\W+", " ", same(r)).strip()
    kinds, full, got = open(a.kinds).read().split("\n"), read(a.full), read(a.got)
    assert len(full) == len(got), (len(full), len(got))
    count = collections.defaultdict(collections.Counter)
    for kind, (q, f), (c, g) in zip(kinds, full, got):
        no = lambda r: r.startswith("I don't know")
        if q == "?":
            r = "right" if ASKED.match(g) else "no answer" if no(g) else "WRONG"
        elif ASKED.match(g):
            r = "asked"
        elif no(g):
            r = "no answer" if no(f) or ASKED.match(f) else "missed"
        else:
            r = "right" if plain(f) == plain(g) else "WRONG"
        count[kind][r] += 1
        count["all"][r] += 1
        if a.show in (r, kind):
            print(f"{r} [{kind}] {' / '.join(c.split(chr(9)))} || {q} => {f[:100]} || {g[:120]}")
    for k, c in sorted(count.items()):
        print(f"{k:8} " + ", ".join(f"{r} {c[r]}" for r in ("right", "asked", "no answer", "missed", "WRONG")))


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    s = p.add_subparsers(dest="do", required=True)
    d = s.add_parser("draw")
    for f in ("almanac", "seed", "out"):
        d.add_argument(f"--{f}", required=True)
    d.add_argument("--qrecc")
    d.add_argument("--n", type=int, default=400)
    d.add_argument("--least", type=int, default=60, help="pages about an item, at least")
    c = s.add_parser("score")
    for f in ("full", "got", "kinds"):
        c.add_argument(f"--{f}", required=True)
    c.add_argument("--show")
    a = p.parse_args()
    if a.do == "score":
        return score(a)
    out = pathlib.Path(a.out)
    out.mkdir(parents=True, exist_ok=True)
    write(out, "drawn", drawn(random.Random(f"{a.seed}/drawn"), items(a.almanac, a.least), a.n))
    if a.qrecc:
        write(out, "real", real(random.Random(f"{a.seed}/real"), a.qrecc, a.n))


if __name__ == "__main__":
    main()
