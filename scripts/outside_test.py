#!/usr/bin/env python3
"""Understanding tests on lines written by other people, and on words peesoML has no facts for.

    outside_test.py --bin target/release/peeso-cli --clinc data_full.json --massive en-US.jsonl
                    --wordnet <WordNet 3.0 dict dir> --names conceptnet.hdc.names
                    --seed N --split dev|heldout [--show] -- <peeso-cli chat source options>

Groups:
  talk        small talk from CLINC150 (CC BY 3.0): right when the reply is a line of that kind
  meaning     "what does X mean" from CLINC150 and MASSIVE (CC BY 4.0): right when the reply is
              the plain question's reply for the longest known phrase in the line, or asks whether
              that question was meant
  elsewhere   CLINC150's out-of-scope questions and requests of other intents from both sets
              (a seeded sample): right when it says it doesn't know, or asks
  new words   questions with no answer whose word has a WordNet synonym with one: right when
              the reply asks about that synonym ("Did you mean …?") or gives its answer

dev uses the datasets' validation part, held-out their test part, so nothing trained on their
training part has seen either. New words are split with the seed. The data is read from the
downloads and not copied here."""
import argparse
import collections
import concurrent.futures as cf
import json
import os
import random
import re
import subprocess
import tempfile

from understand_test import Chat, SAYS, UNKNOWN, ASKS, says

TALK = {"greeting": ["greet", "howareyou"], "goodbye": ["bye"], "thank_you": ["thanks"], "are_you_a_bot": ["whoareyou"], "what_is_your_name": ["whoareyou"], "what_can_i_ask_you": ["whoareyou"]}
MEANING = {"definition", "qa_definition"}
# Things chat does answer, one way or another, so they are no test of staying silent.
OURS = {"calculator", "date", "time", "yes", "no", "maybe", "qa_maths", "datetime_query", "general_greet", "qa_factoid", "general_quirky", "measurement_conversion", "meaning_of_life", "repeat"}
# Words a concept never is, though ConceptNet has them.
CUES = set("what is are the a an of does do did mean means meaning definition define word words term tell me explain can you could please i in for to by it that this whats what's give know want need how would say about with and when someone they my your on be if like get which find out kind entail actual exact".split())
FILLER = ["hello"] * 6


def load(a):
    clinc = json.load(open(a.clinc, encoding="utf-8"))
    part, massive = ("val", "dev") if a.split == "dev" else ("test", "test")
    lines = [(i, t, "") for t, i in clinc[part]] + [("oos", t, "") for t, _ in clinc["oos_" + part]]
    for row in open(a.massive, encoding="utf-8"):
        j = json.loads(row)
        if j["partition"] == massive:
            slot = re.search(r"\[definition_word : ([^\]]+)\]", j["annot_utt"])
            lines.append((j["intent"], j["utt"], slot[1] if slot else ""))
    return lines


def synonyms(a, names):
    """word -> its synonyms, for one-word nouns with a single WordNet sense."""
    senses, members = collections.defaultdict(list), {}
    for row in open(os.path.join(a.wordnet, "data.noun"), encoding="latin-1"):
        if row.startswith("  "):
            continue
        f = row.split()
        words = [f[4 + 2 * i].lower().replace("_", " ") for i in range(int(f[3], 16))]
        members[f[0]] = words
        for w in words:
            senses[w].append(f[0])
    one = {w: [m for m in members[s[0]] if m != w and m in names] for w, s in senses.items() if len(s) == 1 and w.isalpha()}
    return {w: m for w, m in one.items() if m}


def main():
    p = argparse.ArgumentParser()
    for f in ("bin", "clinc", "massive", "wordnet", "names", "seed"):
        p.add_argument("--" + f, required=True)
    p.add_argument("--split", choices=["dev", "heldout"], required=True)
    p.add_argument("--only", help="one group")
    p.add_argument("--show", action="store_true")
    p.add_argument("chat", nargs="*")
    a = p.parse_args()
    rng = random.Random(f"{a.seed}/{a.split}")
    names = {row.rstrip("\n").split("\t")[1] for row in open(a.names, encoding="utf-8")}
    lines = load(a)
    lang = says()
    results = []
    with tempfile.TemporaryDirectory() as tmp, cf.ThreadPoolExecutor(os.cpu_count()) as pool:
        chat = Chat(a.bin, a.chat, tmp)

        def replies(asked, tag):
            """The reply to each line, each on its own in the conversation."""
            parts = [asked[i::4] for i in range(4)]
            run = lambda n: chat.session([x for t in parts[n] for x in [*FILLER, t]], f"{tag}{n}")[len(FILLER)::len(FILLER) + 1] if parts[n] else []
            out = [None] * len(asked)
            for n, got in enumerate(pool.map(run, range(4))):
                out[n::4] = got
            return out

        def judge(group, line, reply, ok):
            unknown, asks = reply.startswith(UNKNOWN), any(x in reply for x in ASKS)
            if group == "elsewhere":
                o = "asked" if asks else "correct" if unknown else "wrong"
            else:
                o = "asked" if ok and asks else "correct" if ok else "unknown" if unknown else "asked wrongly" if asks else "wrong"
            results.append((group, line, reply, o))

        wanted = lambda g: a.only in (None, g)
        talk = [(i, t) for i, t, _ in lines if i in TALK and wanted("talk")]
        for (i, t), r in zip(talk, replies([t for _, t in talk], "t")):
            good = [lang[s] for act in TALK[i] for s in SAYS[act]]
            judge("talk", t, r, any(r.startswith(g) for g in good) or "whoareyou" in TALK[i] and '"who are you?"' in r)

        meaning = []
        for i, t, slot in lines:
            if i in MEANING and wanted("meaning"):
                w = re.sub(r"[^\w' ]", " ", t.lower()).split()
                grams = [" ".join(w[s:s + n]) for n in range(4, 0, -1) for s in range(len(w) - n + 1) if not {w[s], w[s + n - 1]} & CUES]
                x = slot.lower() if slot.lower() in names else next((g for g in grams if g in names), None)
                if x and not slot or slot.lower() in names:
                    meaning.append((t, x))
        plain = replies([f"what is {x}?" for _, x in meaning], "p")
        for (t, x), want, r in zip(meaning, plain, replies([t for t, _ in meaning], "m")):
            if not want.startswith(UNKNOWN):
                judge("meaning", t, r, r == want or f'"what is {x}?"' in r)

        away = sorted({t for i, t, _ in lines if i == "oos"}) + rng.sample(sorted({t for i, t, _ in lines if i not in OURS | MEANING | set(TALK) | {"oos"}}), 700)
        for t, r in zip(away, replies(away, "a")) if wanted("elsewhere") else []:
            judge("elsewhere", t, r, False)

        syn = synonyms(a, names)
        words = sorted(syn)
        random.Random(f"{a.seed}/words").shuffle(words)
        words = [] if not wanted("new words") else words[:6000] if a.split == "dev" else words[6000:12000]
        for n, form in enumerate(["what is {}?", "what is {} used for?", "where is {}?", "what does {} cause?"]):
            none = [w for w, r in zip(words, replies([form.format(w) for w in words], f"w{n}")) if r.startswith(UNKNOWN) or any(x in r for x in ASKS)]
            mates = sorted({m for w in none for m in syn[w]})
            known = {m: r for m, r in zip(mates, replies([form.format(m) for m in mates], f"k{n}")) if not r.startswith(UNKNOWN) and not any(x in r for x in ASKS)}
            new = [w for w in none if any(m in known for m in syn[w])][:75]
            for w, r in zip(new, replies([form.format(w) for w in new], f"n{n}")):
                hit = any(m in known and (form.format(m) in r or r == known[m] or r.endswith(" " + known[m])) for m in syn[w])
                judge("new words", form.format(w) + f"  [{', '.join(m for m in syn[w] if m in known)}]", r, hit)

    kinds = ["correct", "asked", "unknown", "asked wrongly", "wrong"]
    table = collections.defaultdict(collections.Counter)
    for g, _, _, o in results:
        table[g][o] += 1
    print(f"split {a.split}, seed {a.seed}\n\n| group | {' | '.join(kinds)} | of |\n|---|{'---|' * 6}")
    for g, c in table.items():
        print(f"| {g} | {' | '.join(str(c[k]) for k in kinds)} | {sum(c.values())} |")
    if a.show:
        for g, line, reply, o in results:
            if o != "correct":
                print(f"{o}\t{g}\t{line}\t{reply[:140]}")


if __name__ == "__main__":
    main()
