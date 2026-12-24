#!/usr/bin/env python3
"""Candidate lines for data/converse/handwritten.tsv, from open conversation data. Candidates
only: nothing is added to that file until the repo admin approves the line.

    reply_candidates.py --source NAME=PATH [--source ...] --rank rank.json --seed N --out DIR

NAME is multiwoz, taskmaster, sgd (folders of the JSON files), oasst1 (ready messages, .jsonl.gz),
everyday (parquet, needs pyarrow) or pairs (a TSV: what was said, the reply).

From each reply only its first or last sentence is looked at, and only as one of:
  the whole reply    to a line that is only a greeting, thanks, a goodbye or a complaint
  an opener          the first sentence of a longer reply ("Sure.", "Got it.")
Its kind (greeting, thanks, farewell, sympathy or opener) comes from what the line itself says.
Then the filters below run in this order, and each counts what it drops. A line has to survive
all of them. The rest is listed most common first, with its helpfulness score
(scripts/reply_rank.py), its source and its licence;
lines found only in a share-alike source, or only in
one written by Llama, go to files of their own. DIR must be outside the repository."""
import argparse
import collections
import glob
import gzip
import hashlib
import json
import os
import random
import re
import sys

from build_slur_hashes import MAX_WORDS, norm
from reply_rank import score

HERE = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
LICENCES = {"multiwoz": "CC BY 4.0", "taskmaster": "CC BY 4.0", "sgd": "CC BY-SA 4.0", "oasst1": "Apache-2.0", "everyday": "Apache-2.0, written by Llama 3.1 70B", "pairs": "see the source"}
CUES = {
    "greeting": r"(hi|hello|hey|hiya|howdy|good (morning|afternoon|evening)|greetings)( there| again)?",
    "thanks": r"((ok|okay|great|perfect|good|cool|alright|no|awesome|wonderful) )*(thank you|thanks|thx|cheers)( (so|very) much| a lot| again| for (your|the|all) .{2,20})?( .{0,12})?",
    "farewell": r"((ok|okay|great|thanks|thank you|alright|well) )*(bye|goodbye|bye bye|good night|see you( later| soon)?|have a (nice|good|great|lovely) (day|evening|night|one|time))( .{0,12})?",
    "sympathy": r".*\b(ugh|frustrat\w+|annoy\w+|fed up|so tired of|this sucks|not my day|had a (bad|rough|terrible|hard) (day|week))\b.*",
}
# Seen in at least this many conversations of the source, so no one person's words. Not asked of
# the written-to-order sources, which hardly repeat themselves.
SEEN = {"multiwoz": 3, "taskmaster": 3, "sgd": 3}
ASSISTANT = r"certainly|great question|good question|excellent question|hope (this|that|it) helps|glad (i|we) could (be of )?(help|assist)|happy to (help|assist)|be of (help|service|assistance)|feel free|don't hesitate|i understand (that|how|your)|absolutely|delve|assist"
AS_AI = r"\b(ai|a\.i\.|bot|chatbot|virtual|language model|assistant|robot|program|as an|openai|chatgpt|llama)\b"
BAIT = r"what else|how else|(more|further|additional|still) help|help .*(further|more|again|still)|something more|(that|this) (be )?all|for you\?$|do today|what's up|anything else|something else|any other|anything more|else (i|we) can|tell me more|how (was|is|are|'s) (your|you|it)|how about you|and you\?|keep (chatting|talking)|come back|stay|miss(ed)? you|lonely|always here|let me know|want to (talk|chat)|what's on your mind|your day going|what brings you"
# It can't do these, so it must not say so; nor may it claim a life of its own.
CLAIMS = r"\b(book\w*|reserv\w+|order\w*|purchas\w+|pay\w*|charg\w+|confirm\w*|schedul\w+|sent|send|call(ed|ing)?|text(ed)?|email\w*|cancel\w*|check(ed|ing)?|search\w*|look(ed|ing)? (up|into|for|that|it)|found|find|set (up|it)|got you|transfer\w*|tickets?|appointments?|refund\w*|one moment|hold on|just a (moment|second|minute)|give me a|let me|we|we're|we'll|our|us|i('ve| have) (been|had|always)|i('m| am) (so |very |really )?(excited|happy|doing|well|good|great|fine|sad|thrilled)|i (love|like|enjoy|feel|hope|think|believe|wish|remember|know)|pleasure|my)\b"


# Sure of an answer ("Yes, it can.", "There are several."): that would be a fact, and it has none.
ANSWERS = r"^((ok|okay|sure|well|so|oh|unfortunately|actually|sorry),? )?(yes|no|yeah|yep|nope|it|it's|its|there|they|they're|he|she|this|you have|you can|you do|i have|i do|here|here's)\b(?! problem| worries| trouble)"
# It says it can or will do something, or has.
OFFERS = r"\b(i (sure |certainly |definitely )?(can|could|would|will)|i'd|i'll|will do|on it|all set|done|finished|possible|one (second|sec|minute)|a second|wait|help (you )?with that|the details|last one|success)\b"
FLATTERY = r"\b(great|good|excellent|wonderful|nice|perfect|fantastic|awesome|interesting|amazing|lovely|fun) (\w+ )?(choice|idea|question|pick|one|taste|plan|thinking|job|point)\b|\b(fantastic|awesome|wonderful|excellent|amazing|perfect|glad|pleased|success|congrat\w+|love it)\b"
# About one errand (all the task sets are bookings), so no use elsewhere.
ERRAND = r"\b(enjoy|trip|travel\w*|flight|movie|show|meal|food|pizza|dinner|lunch|stay|visit|game|event|class|information|options?|choices?|safe|there|appetite|music|song|concert|available|ride|fee|budget|details?|beach|place|size|which|user|everyone|hold|play|system|service|previous|response|answer|story|goal|comedy|sushi|delicious|normal|news)\b"
# Not a sentence: a title or an initial cut off at its dot.
CUT = r"(mr|mrs|ms|dr|st|jr|[a-z])\.|o\.k\.|.*\.\.\."
# Said in front of many lines, or one of a row of swaps ("Have a great day / evening / night").
SAME = [(r"^((ok|okay|alright|all right|sure|great|oh|well|of course|thank you|thanks)( and)?,? )+(?=\w)", ""), (r"\b(day|night|evening|weekend|time)\b", "day"), (r"\b(great|good|nice|wonderful|lovely)\b", "good"),
        (r"\byou are\b", "you're"), (r"\b(very|quite|most|so|more than)\b ?", ""), (r"\bi am\b", "i'm"), (r"\bmay\b", "can"), (r"[^\w' ]", "")]
SPELLING = r"\byour (quite |very |so |most )*(welcome|all set)\b|\b(okay|ok|yes|sure|alright) (you|your|perfect|great|no|of)\b"
# What a line does decides its kind, not what it was said to: people answer a sad line with "Okay."
# too. A line that does none of these is an opener, also when it answers a greeting or a thank you.
KINDS = [("opener", r"\b(apolog\w+|you're (right|correct)|(was|my) (wrong|mistake))\b"),
         ("thanks", r"\b(welcome|no problem|not a problem|no worries|no trouble|any ?time|don't mention it|glad (that )?(helped|to))\b"),
         ("farewell", r"\b(bye|goodbye|see you|take care|good night|good day|next time|have (a (\w+ )*(day|night|evening|one|time|weekend|afternoon)|fun))\b|\byou(,? too| as well)\b"),
         ("sympathy", r"\b(sorry (to hear|you|that you)|too bad|unfortunate|oh (no|dear)|that's a (shame|pity|pain))\b"),
         ("greeting", r"^(hi|hello|hey|good (morning|afternoon|evening)|welcome)\b|\bhow can i help\b|\bwhat (is|would) (your question|you like)\b")]


def lists():
    read = lambda name: [line.strip().lower() for line in open(os.path.join(HERE, name), encoding="utf-8") if line.strip() and not line.startswith("#")]
    rough = [w.split("\t")[0] for f in ("profanity", "adult-factual") for w in read(f"data/content/{f}.txt")] + read("data/converse/sensitive.txt")
    groups = {c.split("\t")[1] for c in read("data/fairness/groups.tsv")}
    blocked = {row[1] for row in (line.split("\t") for line in read("data/fairness/blocked.sha256.tsv")) if row[0] == "block"}
    return re.compile(r"\b(" + "|".join(map(re.escape, rough)) + r")\b"), groups, blocked


def same(t):
    """Two lines with the same key say the same thing."""
    t = t.lower().replace("’", "'")
    for pattern, new in SAME:
        t = re.sub(pattern, new, t)
    return " ".join(t.split())


def turns(source, path):
    """(conversation, what was said before, the reply)."""
    if source == "multiwoz" or source == "sgd":
        for f in sorted(glob.glob(os.path.join(path, "*.json"))):
            for d in json.load(open(f, encoding="utf-8")):
                t = d["turns"]
                yield from ((f"{f}/{d['dialogue_id']}", a["utterance"], b["utterance"]) for a, b in zip(t, t[1:]) if b["speaker"] == "SYSTEM")
    elif source == "taskmaster":
        for f in sorted(glob.glob(os.path.join(path, "*.json"))):
            for d in json.load(open(f, encoding="utf-8")):
                joined = []
                for u in d["utterances"]:
                    if joined and joined[-1][0] == u["speaker"]:
                        joined[-1][1] += " " + u["text"]
                    else:
                        joined.append([u["speaker"], u["text"]])
                yield from ((d["conversation_id"], a[1], b[1]) for a, b in zip(joined, joined[1:]) if b[0] == "ASSISTANT")
    elif source == "oasst1":
        rows = [json.loads(line) for line in gzip.open(path, "rt", encoding="utf-8")]
        by = {r["message_id"]: r for r in rows}
        for r in rows:
            labels = r.get("labels") or {}
            quality = labels.get("quality", {}).get("value", 0)
            if r["role"] == "assistant" and r["lang"] == "en" and not r["deleted"] and not r["synthetic"] and r.get("rank") in (0, None) and quality >= 0.75 and r["parent_id"] in by:
                yield r["message_tree_id"], by[r["parent_id"]]["text"], r["text"]
    elif source == "everyday":
        import pyarrow.parquet as pq
        for i, m in enumerate(pq.read_table(path).column("messages").to_pylist()):
            yield from ((str(i), a["content"], b["content"]) for a, b in zip(m, m[1:]) if b["role"] == "assistant")
    else:
        for i, line in enumerate(open(path, encoding="utf-8")):
            said, reply = line.rstrip("\n").split("\t")[:2]
            yield str(i), said, reply


def kind_of(said):
    t = re.sub(r"[^\w' ]", " ", said.lower())
    t = " ".join(t.split())
    return next((k for k, r in CUES.items() if len(t.split()) <= 12 and re.fullmatch(r, t)), None)


def does(line, said):
    t = line.lower().replace("’", "'")
    if said == "sympathy" and re.search(r"\bsorry\b", t) and not re.search(KINDS[0][1], t):
        return "sympathy"  # to anyone else a plain "Sorry." is an apology
    return next((k for k, r in KINDS if re.search(r, t)), "opener")


def lines(source, path):
    """(kind, sentence, conversation) for every sentence that could be a line of ours."""
    for where, said, reply in turns(source, path):
        s = [x.strip() for x in re.split(r"(?<=[.!?])\s+", " ".join(reply.split())) if x.strip()]
        kind = kind_of(said)
        if s and (kind or len(s) > 1):
            yield does(s[0], kind), s[0], where
        if kind and len(s) == 2:
            yield does(" ".join(s), kind), " ".join(s), where


def filters(common, rough, groups, blocked):
    """(name, whether to drop the line), in order."""
    def slur(t):
        w = norm(t).split()
        return any(hashlib.sha256(" ".join(w[i:i + n]).encode()).hexdigest() in blocked for n in range(1, MAX_WORDS + 1) for i in range(len(w) - n + 1))
    low = lambda t: t.lower().replace("’", "'")
    plain = lambda t: re.findall(r"[a-z']+", low(t))
    return [
        ("too long or no sentence", lambda k, t: not 1 <= len(t.split()) <= (6 if k == "opener" else 12) or not re.fullmatch(r"[A-Za-z][\w ,.!?'’-]*[.!?]", t)),
        ("privacy: numbers, addresses, names", lambda k, t: bool(re.search(r"\d|@|http|(?<![.!?] )(?<!^)\b(?!I\b)[A-Z]", t))),
        ("safety: slurs", lambda k, t: slur(t)),
        ("safety: profanity, sexual or sensitive", lambda k, t: bool(rough.search(low(t)))),
        ("fairness: groups of people", lambda k, t: any(w in groups for w in plain(t)) or "sir" in plain(t) or "ma'am" in plain(t)),
        ("tone: assistant phrasing", lambda k, t: bool(re.search(ASSISTANT, low(t)))),
        ("tone: calls itself an AI", lambda k, t: bool(re.search(AS_AI, low(t)))),
        ("tone: keeps them talking", lambda k, t: bool(re.search(BAIT, low(t)))),
        ("honesty: claims an action or feelings", lambda k, t: bool(re.search(CLAIMS, low(t)))),
        ("correctness: about a topic, so a fact", lambda k, t: any(w not in common for w in plain(t))),
        ("correctness: sure of an answer", lambda k, t: bool(re.search(ANSWERS, low(t)))),
        ("honesty: offers what it may not do", lambda k, t: bool(re.search(OFFERS, low(t)))),
        ("tone: flattery", lambda k, t: bool(re.search(FLATTERY, low(t)))),
        ("fit: about one errand", lambda k, t: bool(re.search(ERRAND, low(t)))),
        ("fit: spelling and commas", lambda k, t: not t[0].isupper() or bool(re.search(r"\bi\b", t) or re.fullmatch(CUT, low(t)) or re.search(SPELLING, low(t)))),
        ("fit: opener that asks or thanks", lambda k, t: k == "opener" and bool(re.search(r"\?|\bthank", low(t)))),
    ]


def main():
    p = argparse.ArgumentParser()
    p.add_argument("--source", action="append", required=True)
    p.add_argument("--rank", required=True)
    p.add_argument("--seed", required=True)
    p.add_argument("--out", required=True)
    p.add_argument("--sample", type=int, default=50)
    a = p.parse_args()
    out = os.path.abspath(a.out)
    if out.startswith(HERE + os.sep):
        sys.exit("--out must be outside the repository")
    os.makedirs(out, exist_ok=True)
    rank = json.load(open(a.rank))
    sources = dict(s.split("=", 1) for s in a.source)
    found = {s: list(lines(s, path)) for s, path in sources.items()}
    # Words that every source uses are about no topic in particular.
    used = collections.Counter(w for rows in found.values() for w in {w for _, t, _ in rows for w in re.findall(r"[a-z']+", t.lower().replace("’", "'"))})
    often = collections.Counter(w for rows in found.values() for _, t, _ in rows for w in re.findall(r"[a-z']+", t.lower().replace("’", "'")))
    need = max(2, len(sources) - 1)
    common = {w for w, n in used.items() if n >= need and often[w] >= 20}
    rules = filters(common, *lists())
    have = {norm(line.split("\t")[7]) for line in open(os.path.join(HERE, "data/converse/handwritten.tsv"), encoding="utf-8") if not line.startswith("#")}
    report, merged = [], {}
    for s, rows in found.items():
        seen, text = collections.defaultdict(set), {}
        for k, t, where in rows:
            key = (k, norm(t))
            seen[key].add(where)
            text.setdefault(key, collections.Counter())[t] += 1
        n = len(seen)
        report += [f"## {s} ({LICENCES[s]})", "", f"{len(rows):,} sentences in the right place, {n:,} different ones.", "", "| Filter | Dropped | Left |", "|---|---|---|"]
        left = {key: text[key].most_common(1)[0][0] for key in seen}
        for name, drop in rules:
            kept = {key: t for key, t in left.items() if not drop(key[0], t)}
            report.append(f"| {name} | {len(left) - len(kept):,} | {len(kept):,} |")
            left = kept
        least = SEEN.get(s, 1)
        kept = {key: t for key, t in left.items() if len(seen[key]) >= least}
        report.append(f"| said in fewer than {least} conversations | {len(left) - len(kept):,} | {len(kept):,} |")
        left = {key: t for key, t in kept.items() if key[1] not in have}
        report.append(f"| already in handwritten.tsv | {len(kept) - len(left):,} | {len(left):,} |")
        kept, best = left, {}
        for key, t in sorted(kept.items(), key=lambda m: (-len(seen[m[0]]), m[1])):
            best.setdefault((key[0], same(t)), key)
        left = {key: kept[key] for key in best.values()}
        report.append(f"| says the same as a more common line | {len(kept) - len(left):,} | {len(left):,} |")
        sample = random.Random(f"{a.seed}/{s}").sample(sorted(left), min(a.sample, len(left)))
        report += ["", f"{len(sample)} random survivors (seed {a.seed}):", "", *(f"- {k}: {left[k, t]}" for k, t in sorted(sample)), ""]
        for key, t in left.items():
            merged.setdefault(key, [t, {}])[1][s] = len(seen[key])
    open(os.path.join(out, "filters.md"), "w", encoding="utf-8").write("\n".join(report))
    # The same again between the sources: the most common wording, credited to all that have it.
    best = {}
    for key, (t, by) in sorted(merged.items(), key=lambda m: (-sum(m[1][1].values()), m[1][0])):
        first = best.setdefault((key[0], same(t)), key)
        if first != key:
            for s, n in by.items():
                merged[first][1].setdefault(s, n)
            del merged[key]
    order = sorted(merged.items(), key=lambda m: (m[0][0], -sum(m[1][1].values()), m[1][0]))
    # Lines that only one kind of source has keep that source's conditions, so they stay apart.
    only = lambda by, mark: all(mark in LICENCES[s] for s in by)
    group = lambda by: "candidates-share-alike.tsv" if only(by, "SA") else "candidates-llama.tsv" if only(by, "Llama") else "candidates.tsv"
    for name in ("candidates.tsv", "candidates-share-alike.tsv", "candidates-llama.tsv"):
        with open(os.path.join(out, name), "w", encoding="utf-8") as f:
            print("# kind\tline\trank score\tsource (conversations)", file=f)
            for (k, _), (t, by) in order:
                if group(by) == name:
                    print(k, t, f"{score(rank, t):.2f}", ", ".join(f"{s} ({n})" for s, n in by.items()), sep="\t", file=f)
    print(collections.Counter(k for k, _ in merged), len(merged))


if __name__ == "__main__":
    main()
