#!/usr/bin/env python3
"""Scores small talk in `chat` replies against labels made by hand.

    talk_score.py --labels short-labels.tsv --replies replies.txt
    talk_score.py --questions questions.txt --replies replies.txt

Replies are what `peeso-cli chat --echo` printed for the lines, in order. Labels: one line each,
`<kind><TAB><line>`, kind one of greeting, thanks, bye, how, who, mood, ack, unsure, no, done,
laugh, opening (several when more than one fits), or `-` for a line that is no small talk. What a line got is told from the
wordings in data/answer.lang. For `--questions`, every line is a real question, and each one that
got a small-talk reply is printed.
"""
import argparse
import collections
import pathlib
import re

KINDS = {  # template name: kinds of line it fits
    "greeting": "greeting", "welcome": "thanks", "bye": "bye done", "how_are_you": "how", "who_are_you": "who", "can_do": "can", "cant": "request", "cant_keep": "request", "which_of": "which", "which_thing": "which", "which_else": "which", "good_mood": "mood ack", "bad_mood": "mood", "invite": "opening",
    "ack": "ack", "unsure": "unsure", "no": "no", "done": "done bye", "laugh": "laugh", "disagree": "no", "listening": "ack unsure", "offer_open": "unsure", "declined": "no done", "unclear": "?",
}
lang = (pathlib.Path(__file__).parent.parent / "data/answer.lang").read_text()
wordings = {}
for name, text in re.findall(r'^say (\w+) => "(.*)"$', lang, re.M):
    base = re.sub(r"_\d+$", "", name)
    if base in KINDS:
        # "OK." says no and declines: one wording can fit several kinds.
        wordings.setdefault(text, set()).update(KINDS[base].split())


def replies(path, lines):
    out, rows = {}, pathlib.Path(path).read_text().splitlines()
    at = 0
    for i, line in enumerate(lines):
        while rows[at] != "> " + line:
            at += 1
        end = at + 1
        nxt = "> " + lines[i + 1] if i + 1 < len(lines) else None
        while end < len(rows) and rows[end] != nxt:
            end += 1
        out[i] = " ".join(rows[at + 1:end]).strip()
        at = end
    return out


p = argparse.ArgumentParser()
p.add_argument("--labels")
p.add_argument("--questions")
p.add_argument("--replies", required=True)
p.add_argument("--quiet", action="store_true")
a = p.parse_args()
if a.questions:
    lines = [l for l in pathlib.Path(a.questions).read_text().splitlines() if l]
    got = replies(a.replies, lines)
    bad = [(q, got[i]) for i, q in enumerate(lines) if got[i] in wordings and wordings[got[i]] != {"?"}]
    asked = sum(wordings.get(r) == {"?"} for r in got.values())
    print(f"{len(lines)} questions: {len(bad)} got a small-talk reply, {asked} were asked back, {sum(r.startswith(chr(73) + ' don') for r in got.values())} got \"I don't know\"")
    for q, r in bad:
        print(f"  {q} -> {r}")
else:
    rows = [l.split("\t") for l in pathlib.Path(a.labels).read_text().splitlines() if l]
    got = replies(a.replies, [r[1] for r in rows])
    score = collections.Counter()
    for i, (kind, line) in enumerate(rows):
        fits = wordings.get(got[i], {"other"})
        if kind != "-":
            what = "right" if fits & set(kind.split()) else "asked what was meant" if fits == {"?"} else "I don't know" if got[i].startswith("I don't know") else "wrong"
            score["small talk: " + what] += 1
        else:
            what = "taken for small talk" if fits != {"?"} and fits != {"other"} else "asked what was meant" if fits == {"?"} else "I don't know" if got[i].startswith("I don't know") else "answered"
            score["no small talk: " + what] += 1
        if what in ("wrong", "taken for small talk") and not a.quiet:
            print(f"  {what}: [{kind}] {line} -> {got[i]}")
    for k, n in sorted(score.items()):
        print(f"{n:5} {k}")
