#!/usr/bin/env python3
"""Understanding tests: does peesoML get what is meant, whatever the wording?

    understand_test.py --bin target/release/peeso-cli --concepts-file concepts.tsv --rasa <checkout>
                       --seed N --split dev|heldout [--show] -- <peeso-cli chat source options>

Black box, so any two builds can be compared. For each line the outcome is one of:
  correct   the reply the plain question gets (or, for small talk, a line of the right kind)
  asked     it asks what was meant
  unknown   "I don't know"
  wrong     any other reply: it answered something else (confidently wrong)

Phrasings, follow-ups and small talk come from data/understand/; concepts from
understand_draw.py. Wordings are split into halves with the seed, and so are the concepts, so
a held-out line has both a wording and a concept the rules were not written against."""
import argparse
import concurrent.futures as cf
import os
import random
import re
import subprocess
import tempfile

HERE = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
ASKS = ("Do you mean", "Did you mean", "What do you mean", "Want me to remember")
UNKNOWN = ("I don't know", "Not that I know of")
SAYS = {"greet": ["greeting"], "share": ["invite"], "thanks": ["welcome"], "bye": ["bye"], "howareyou": ["how_are_you"],
        "whoareyou": ["who_are_you"], "good": ["good_mood"], "sad": ["bad_mood", "frustration"]}
# Rasa intent -> act, per example file (Apache 2.0, read from the checkout, not copied here).
RASA = {"examples/moodbot/data/nlu.yml": {"greet": "greet", "goodbye": "bye", "mood_great": "good", "mood_unhappy": "sad", "bot_challenge": "whoareyou"},
        "examples/formbot/data/nlu.yml": {"greet": "greet", "thankyou": "thanks"}}


# Real messages to Rasa's own help bot: nothing peesoML knows about, so it should say so.
ELSEWHERE = "data/test_nlu_no_responses/sara_nlu_data.yml"


def rows(name):
    with open(os.path.join(HERE, "data/understand", name), encoding="utf-8") as f:
        return [line.rstrip("\n").split("\t") for line in f if line.strip() and not line.startswith("#")]


def elsewhere(root):
    text = open(os.path.join(root, ELSEWHERE), encoding="utf-8").read()
    found = {re.sub(r"\[([^\]]*)\]\([^)]*\)", r"\1", m).strip() for m in re.findall(r"^    - (.+)$", text, re.M)}
    return [[line] for line in found if len(line.split()) > 2]


def rasa_lines(root):
    out = []
    for path, acts in RASA.items():
        act = None
        for line in open(os.path.join(root, path), encoding="utf-8"):
            if m := re.match(r"\s*- intent:\s*(\S+)", line):
                act = acts.get(m[1])
            elif act and (m := re.match(r"\s{4,}- (.+)", line)):
                out.append([act, m[1].strip()])
    return out


def half(items, seed, split, key):
    items = sorted(set(map(tuple, items)))
    random.Random(f"{seed}/{key}").shuffle(items)
    mid = (len(items) + 1) // 2
    return sorted(items[:mid] if split == "dev" else items[mid:])


class Chat:
    def __init__(self, binary, args, tmp):
        self.cmd, self.tmp = [binary, "chat", "--echo", *args], tmp

    def session(self, lines, n):
        """The reply to each line of one conversation, with an empty personal store."""
        store = os.path.join(self.tmp, f"p{n}", "personal.hdc")
        os.makedirs(os.path.dirname(store), exist_ok=True)
        out = subprocess.run([*self.cmd, "--personal", store], input="\n".join(lines) + "\n", capture_output=True, text=True, check=True).stdout
        replies, at = [], 0
        for i, line in enumerate(lines):
            start = out.index(f"> {line}\n", at) + len(line) + 3
            at = out.index(f"\n> {lines[i + 1]}\n", start - 1) if i + 1 < len(lines) else len(out)
            replies.append(out[start:at].strip())
        return replies


def outcome(reply, ok):
    if ok:
        return "correct"
    if any(a in reply for a in ASKS):
        return "asked"
    return "unknown" if reply.startswith(UNKNOWN) else "wrong"


def says():
    text = open(os.path.join(HERE, "data/answer.lang"), encoding="utf-8").read()
    return dict(re.findall(r'^say (\w+) => "(.*)"$', text, re.M))


def main():
    p = argparse.ArgumentParser()
    p.add_argument("--bin", required=True)
    p.add_argument("--concepts-file", required=True)
    p.add_argument("--rasa", required=True)
    p.add_argument("--seed", required=True)
    p.add_argument("--split", choices=["dev", "heldout"], required=True)
    p.add_argument("--per", type=int, default=6, help="concepts per wording")
    p.add_argument("--show", action="store_true")
    p.add_argument("chat", nargs="*")
    a = p.parse_args()
    concepts = {}
    for line in open(a.concepts_file, encoding="utf-8"):
        if not line.startswith("#"):
            kind, x, y = line.rstrip("\n").split("\t")
            concepts.setdefault(kind, []).append((x, y))
    concepts = {k: half(v, a.seed, a.split, "concepts/" + k) for k, v in concepts.items()}
    rng = random.Random(f"{a.seed}/{a.split}")
    fill = lambda t, c: t.replace("{x}", c[0]).replace("{y}", c[1])
    results = []  # group, line, plain question, reply, outcome
    with tempfile.TemporaryDirectory() as tmp, cf.ThreadPoolExecutor(os.cpu_count()) as pool:
        chat = Chat(a.bin, a.chat, tmp)
        filler = ["hello"] * 6  # clears recent topics and follow-up memory between questions

        def ask_kind(job):
            n, kind, plain, wordings = job
            answered = [c for c, r in zip(concepts[kind], [r for q in [chat.session([l for c in concepts[kind] for l in [*filler, fill(plain, c)]], f"{n}a")] for r in q[len(filler)::len(filler) + 1]]) if not r.startswith(UNKNOWN)]
            r2 = random.Random(f"{a.seed}/{a.split}/{kind}")
            pairs = [(w, c) for w in wordings for c in r2.sample(answered, min(a.per, len(answered)))]
            lines = [l for w, c in pairs for l in [*filler, fill(plain, c), *filler, fill(w, c)]]
            got = chat.session(lines, f"{n}b")
            step = 2 * len(filler) + 2
            out = []
            for i, (w, c) in enumerate(pairs):
                want, reply = got[i * step + len(filler)], got[i * step + step - 1]
                out.append((kind, fill(w, c), fill(plain, c), reply, outcome(reply, reply == want)))
            return out

        kinds = {}
        for kind, text in rows("phrasings.tsv"):
            kinds.setdefault(kind, []).append(text)
        jobs = [(n, k, v[0][1:], [t for (t,) in half([[t] for t in v[1:]], a.seed, a.split, "wording/" + k)]) for n, (k, v) in enumerate(kinds.items())]
        for r in pool.map(ask_kind, jobs):
            results += r

        lang = says()
        small = {}
        for act, line in rows("smalltalk.tsv") + rasa_lines(a.rasa):
            small.setdefault(act, []).append([line])
        for act, lines in sorted(small.items()):
            lines = [t for (t,) in half(lines, a.seed, a.split, "talk/" + act)]
            got = chat.session([l for t in lines for l in ["what is a zzqx?", t]], "s" + act)[1::2]
            good = [lang[s] for s in SAYS[act] if s in lang]
            results += [("talk:" + act, t, "", r, outcome(r, any(r.startswith(g) for g in good))) for t, r in zip(lines, got)]

        strays = [t for (t,) in half(elsewhere(a.rasa), a.seed, a.split, "elsewhere")]
        for n in pool.map(lambda c: (c, chat.session([l for t in c[1] for l in ["hello", t]], f"e{c[0]}")[1::2]), [(i, strays[i::4]) for i in range(4)]):
            for t, r in zip(n[0][1], n[1]):
                o = outcome(r, False)
                results.append(("not ours", t, "", r, "correct" if o == "unknown" else o))

        def ask_follow(job):
            n, first, follow, full, c = job
            opening = [*filler, fill(first, c)]
            reply = chat.session([*opening, fill(follow, c)], f"f{n}")[-1]
            if full == "?":
                o = outcome(reply, False)
                return ("follow-up:none", f"{fill(first, c)} / {fill(follow, c)}", "?", reply, "correct" if o in ("asked", "unknown") else o)
            want = chat.session([*opening, fill(full, c)], f"g{n}")[-1]
            return ("follow-up", f"{fill(first, c)} / {fill(follow, c)}", fill(full, c), reply, outcome(reply, reply == want) if not want.startswith(UNKNOWN) else None)

        xs = [x for k in ("what", "used", "where", "effects") for x, _ in concepts[k]]
        jobs = [(f"{i}_{j}", *f, tuple(rng.sample(xs, 2))) for i, f in enumerate(half(rows("followups.tsv"), a.seed, a.split, "follow-ups")) for j in range(2 * a.per)]
        results += [r for r in pool.map(ask_follow, jobs) if r[4]]
    table = {}
    for g, *_, o in results:
        table.setdefault(g, dict.fromkeys(["correct", "asked", "unknown", "wrong"], 0))[o] += 1
    print(f"split {a.split}, seed {a.seed}\n\n| group | correct | asked | unknown | wrong | of |\n|---|---|---|---|---|---|")
    totals = {}
    for g, c in table.items():
        top = "small talk" if g.startswith("talk") else "follow-ups" if g.startswith("follow") else "not ours" if g == "not ours" else "rephrasings"
        for t in (top,) if top == "not ours" else (top, "all"):
            totals[t] = {k: totals.get(t, {}).get(k, 0) + v for k, v in c.items()}
    for g, c in [*((g, c) for g, c in table.items() if g != "not ours"), *((f"**{k}**", v) for k, v in totals.items())]:
        print(f"| {g} | {c['correct']} | {c['asked']} | {c['unknown']} | {c['wrong']} | {sum(c.values())} |")
    if a.show:
        for g, line, plain, reply, o in results:
            if o != "correct":
                print(f"{o}\t{g}\t{line}\t[{plain}]\t{reply[:140]}")


if __name__ == "__main__":
    main()
