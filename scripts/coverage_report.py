#!/usr/bin/env python3
"""Which kinds of question most often end in "I don't know".

    coverage_report.py REPLIES.tsv [--examples 3] [--seed N]

REPLIES.tsv has question and reply per line, tab-separated (scripts/pool_test.py --out, its last
column). Kinds are told by general patterns in the question alone, first match wins, and never by
the reply. Prints a Markdown table, the kinds with the most misses first, and examples drawn by
seed."""
import argparse
import collections
import random
import re

KINDS = [
    ("sort or pick from a given list", r"\b(classify|categori[sz]e|which (of|one)|(of|from) (the|these) following|the following|identify which|identify (the|each|whether)|tell me whether|odd one out|label each|separate|sort)\b|:.*,.*,"),
    ("write something", r"^(please )?(write|draft|compose|rewrite|create|generate|make up|come up with|tell me a (story|joke)|summari[sz]e|translate)\b"),
    ("compare two things", r"\b(difference|differences|differ|compare|similar(ity|ities)?|versus|vs|better than|better:|have in common)\b"),
    ("list or name some", r"\b(list|name|give me|provide|tell me)\b.*\b(\d+|some|few|two|three|four|five|six|seven|ten|all|different|list|names?|examples?|ideas?|reasons?|ways|things)\b|^(what|which) (are|were) (\w+ ){0,3}?(some|the (top|best|most|main|different|types|names|key|major|various|primary|\d+|two|three|four|five|six|seven|ten)|good|examples|\d+|two|three|four|five|six|seven|ten|ways|types|reasons)\b|^(list|name)\b"),
    ("advice, opinion or \"the best\"", r"\b(should i|should you|should we|best|do you think|recommend|suggest|tips|advice|ideas?|your (favou?rite|opinion|thoughts?)|worth|good (way|place|gift)|can i)\b"),
    ("how to do something", r"^(how (do|can|would|could|should|to|does one)|what (steps|is the (process|way)))\b.*\b(i|you|we|one|to|someone|people)\b|^how to\b"),
    ("how much, how many, how long", r"\bhow (much|many|long|old|tall|far|big|large|high|deep|fast|often|heavy|wide)\b"),
    ("who", r"^(who|whose|whom)\b|\bby whom\b|\bwho (is|was|were|are|did|won|wrote|invented)\b"),
    ("when, what year", r"^when\b|\b(what|which) (year|date|day|month|century|decade|time)\b"),
    ("where, which place", r"^where\b|\b(what|which) (country|city|state|continent|place|river|capital|town)\b|\bcapital of\b"),
    ("why", r"^why\b|\bwhy (is|are|do|does|did|was|were)\b"),
    ("how something works", r"^how\b|\bexplain\b|\bdescribe\b"),
    ("yes or no", r"^(is|are|was|were|do|does|did|can|could|has|have|had|will|would|should|am)\b"),
    ("what is X", r"^(what|whats|what's|what’s) (?!.*\b(most|first|last|largest|highest|biggest|longest)\b)(is|are|was|were|does|do)? ?(meant by |the meaning of |the definition of )?(an? |the )?([\w'’.\-]+ ?){1,3}( mean)?\s*\??$|^(define|tell me about)\b"),
    ("one fact about something", r"^(what|which|in what|in which|on what|at what)\b"),
]
RULES = [(name, re.compile(p, re.I)) for name, p in KINDS]


def kind(question):
    q = re.sub(r"^(hey|hi|hello|please|ok|so|well)[, ]+", "", question.strip(), flags=re.I)
    return next((name for name, r in RULES if r.search(q)), "other wording")


def outcome(reply):
    if reply.startswith("I don't know"):
        return "unknown"
    if reply.startswith("Not that I know"):
        return "unconfirmed"
    return "asked" if reply.startswith(("Did you mean", "What do you mean")) else "answered"


def main():
    p = argparse.ArgumentParser()
    p.add_argument("replies")
    p.add_argument("--examples", type=int, default=3)
    p.add_argument("--seed", default="0")
    a = p.parse_args()
    rows = [(c[0], c[-1]) for c in (line.rstrip("\n").split("\t") for line in open(a.replies, encoding="utf-8")) if len(c) > 1]
    table, missed = collections.defaultdict(collections.Counter), collections.defaultdict(list)
    for question, reply in rows:
        k, o = kind(question), outcome(reply)
        table[k][o] += 1
        if o == "unknown":
            missed[k].append(question)
    total = collections.Counter()
    print('| kind of question | asked | "I don\'t know" | share | "not that I know of" | asked back | answered |\n|---|---|---|---|---|---|---|')
    for k, c in sorted(table.items(), key=lambda x: -x[1]["unknown"]):
        total.update(c)
        n = sum(c.values())
        print(f"| {k} | {n} | {c['unknown']} | {c['unknown'] / n:.0%} | {c['unconfirmed']} | {c['asked']} | {c['answered']} |")
    n = sum(total.values())
    print(f"| all | {n} | {total['unknown']} | {total['unknown'] / n:.0%} | {total['unconfirmed']} | {total['asked']} | {total['answered']} |")
    rng = random.Random(a.seed)
    for k, qs in sorted(missed.items(), key=lambda x: -len(x[1])):
        print(f"\n**{k}**\n" + "\n".join(f"- {q}" for q in rng.sample(qs, min(a.examples, len(qs)))))


if __name__ == "__main__":
    main()
