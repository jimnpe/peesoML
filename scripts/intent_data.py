#!/usr/bin/env python3
"""Training lines for the intent classifier, as class<TAB>line.

    intent_data.py --clinc data_full.json --massive en-US.jsonl --names conceptnet.hdc.names --seed N
                   [--rasa <checkout>] [--part train|tune] [--missed missed.tsv] > intents.tsv

From CLINC150 (CC BY 3.0) and MASSIVE (CC BY 4.0), their training parts only: small talk and
definitions become our classes, every other request becomes "none", so the classifier learns
what is not for it. Neither set asks what things are used for, where they are found and so on;
those come from the dev half of data/understand/phrasings.tsv (split as in understand_test.py),
filled with concepts drawn from ConceptNet's names. --rasa adds the dev half of the messages to
Rasa's own help bot (Apache 2.0) to "none": people asking a bot about bots. `--part tune` writes the lines the cut-offs
are chosen on: the sets' validation parts, CLINC150's out-of-scope lines among them.
--missed adds the user's own labelled missed questions (`peeso-cli missed export`)."""
import argparse
import json
import random
import re

from understand_test import elsewhere, half, rows

MAP = {"greeting": "greeting", "goodbye": "bye", "thank_you": "thanks", "are_you_a_bot": "whoareyou", "what_is_your_name": "whoareyou",
       "what_can_i_ask_you": "whoareyou", "definition": "what", "qa_definition": "what", "general_greet": "greeting"}
# Neither ours nor clearly somebody else's: too mixed to learn from.
MIXED = {"general_quirky", "qa_factoid", "meaning_of_life", "yes", "no", "maybe", "repeat", "general_joke"}
# The labels of `peeso-cli missed label` that have another name here.
LABELS = {"used-for": "used", "what-if": "whatif", "why": "causes", "talk": "none", "other": "none"}
FILLS = 40


def main():
    p = argparse.ArgumentParser()
    for f in ("clinc", "massive", "names", "seed"):
        p.add_argument("--" + f, required=True)
    p.add_argument("--part", choices=["train", "tune"], default="train")
    p.add_argument("--rasa")
    p.add_argument("--missed")
    a = p.parse_args()
    clinc_part, massive_part = ("train", "train") if a.part == "train" else ("val", "dev")
    clinc = json.load(open(a.clinc, encoding="utf-8"))
    lines = [(i, t) for t, i in clinc[clinc_part]] + [("oos", t) for t, _ in clinc["oos_" + clinc_part]]
    for row in open(a.massive, encoding="utf-8"):
        j = json.loads(row)
        if j["partition"] == massive_part:
            lines.append((j["intent"], j["utt"]))
    out = [("oos" if i == "oos" and a.part == "tune" else MAP.get(i, "none"), t) for i, t in lines if i not in MIXED]
    if a.part == "train":
        rng = random.Random(f"{a.seed}/fill")
        names = [n for n in (row.rstrip("\n").split("\t")[1] for row in open(a.names, encoding="utf-8")) if re.fullmatch(r"[a-z]{3,12}( [a-z]{3,12})?", n)]
        wordings = {}
        for kind, text in rows("phrasings.tsv"):
            wordings.setdefault(kind, []).append(text)
        for kind, texts in sorted(wordings.items()):
            for (t,) in [(texts[0][1:],), *half([[t] for t in texts[1:]], a.seed, "dev", "wording/" + kind)]:
                for _ in range(FILLS):
                    out.append((kind, t.replace("{x}", rng.choice(names)).replace("{y}", rng.choice(names))))
        for act, name in (("share", "opening"), ("howareyou", "howareyou")):
            talk = [[t] for k, t in rows("smalltalk.tsv") if k == act]
            out += [(name, t) for (t,) in half(talk, a.seed, "dev", "talk/" + act) for _ in range(FILLS // 4)]
        if a.rasa:
            out += [("none", t) for (t,) in half(elsewhere(a.rasa), a.seed, "dev", "elsewhere")]
        if a.missed:
            for row in open(a.missed, encoding="utf-8"):
                label, question, _ = row.rstrip("\n").split("\t")
                out += [(LABELS.get(label, label), question)] * 10
    for label, text in sorted(set(out)) if a.part == "tune" else sorted(out):
        print(label, " ".join(text.split()), sep="\t")


if __name__ == "__main__":
    main()
