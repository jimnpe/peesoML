#!/usr/bin/env python3
"""Check facts that peeso states from the almanac against the English Wikipedia article (held-out, scored once).

    fact_check.py draw  world.almanac --seed N --per-group 60 --exclude used_ids.txt [--group births --born-from 1900] > drawn.tsv
    fact_check.py ask   drawn.tsv --chat "bash hc.sh" --per-group 60 > asked.tsv
    fact_check.py read  asked.tsv > read.tsv

With --search-always in the chat command, replies come from the pages peeso reads.

Groups: births, deaths, birthplaces, founders, when something was built, written, painted or
otherwise made ("began"), authors, capitals, where places are, and how many people live there. `draw` takes items at random within each group, three times more than
needed; `ask` puts each to peeso and keeps the first replies per group that state the fact; `read`
fetches the item through Wikidata's single-item address (allowed by its robots.txt), takes its
English Wikipedia page, and copies the infobox lines and lead sentences that bear on the fact, for
a person to mark. Requests go one at a time, with a pause, and wait as long as a site asks."""
import argparse
import json
import random
import re
import subprocess
import sys
import time
import urllib.error
import urllib.parse
import urllib.request

AGENT = "peesoML-fact-check/0.1 (https://github.com/jimnpe/peesoML)"
PROPS = {"born": "births", "died": "deaths", "born_in": "birthplaces", "founder": "founders", "founded": "began", "author": "authors", "capital": "capitals", "in": "places", "people": "populations"}
BEGAN = {"built": "built", "made": "made", "painted": "painted", "written": "written", "composed": "composed", "created": "created", "attributed": "written"}
FIELDS = {
    "births": r"birth[_ ]?date|born",
    "deaths": r"death[_ ]?date|died",
    "birthplaces": r"birth[_ ]?place|born|place[_ ]of[_ ]birth",
    "founders": r"founders?|founded[_ ]?by|key[_ ]people|creators?|established[_ ]by",
    "began": r"built|completed|opened|construction|start|year|date|released|pub[_ ]?date|published|written|composed|premiere|created|first|launched|introduced|inception|release",
    "authors": r"author|writer|written[_ ]?by|creator|artist|composer|lyricist|playwright",
    "capitals": r"capital|seat",
    "places": r"location|country|state|region|province|subdivision|county|district|city|parent|located|headquarters",
    "populations": r"population|pop|census",
}
LEAD = {
    "births": r"\bborn\b|\(\s*\d|\bb\. ",
    "deaths": r"\bdied\b|\bdeath\b|–\s*\d",
    "birthplaces": r"\bborn\b|\bnative\b",
    "founders": r"found|establish|creat|start|form",
    "began": r"built|construct|complet|written|wrote|paint|compos|creat|releas|publish|made|design|open",
    "authors": r"written|wrote|author|by\b|novel|play|poem|book",
    "capitals": r"capital|seat",
    "places": r"located|\bin\b|situated|part of",
    "populations": r"population|inhabitants|people|residents|census",
}


def question(group, name, sort):
    return {
        "births": f"When was {name} born?",
        "deaths": f"When did {name} die?",
        "birthplaces": f"Where was {name} born?",
        "founders": f"Who founded {name}?",
        "began": f"When was {name} {BEGAN.get(sort, 'created')}?",
        "authors": f"Who wrote {name}?",
        "capitals": f"What is the capital of {name}?",
        "places": f"Where is {name}?",
        "populations": f"How many people live in {name}?",
    }[group]


def draw(a):
    used = set(open(a.exclude).read().split()) if a.exclude else set()
    best, pools = {}, {}
    for line in open(a.almanac, encoding="utf-8"):
        f = line.rstrip("\n").split("\t")
        if len(f) < 7 or f[1] != "=":
            continue
        if int(f[3]) > best.get(f[0], (0, ""))[0]:
            best[f[0]] = (int(f[3]), f[2])
        if f[2] in used:
            continue
        for c in f[7:]:
            prop = c.split("|")[0]
            group = PROPS.get(prop)
            if group == "began" and f[6] not in BEGAN:
                continue
            if a.group and group != a.group:
                continue
            # Births told only from a year on: every year in the date as stored is that year or later.
            years = [int(y) for y in re.findall(r"\b\d{3,4}\b", c.split("|")[1])]
            if group == "births" and a.born_from and (not years or min(years) < a.born_from or re.search(r"BC|AD|century|\d0s\b", c)):
                continue
            if group and (f[2], group) not in pools.get(group, {}):
                pools.setdefault(group, {})[(f[2], group)] = (f[0], f[4], f[5], f[6], c.split("|")[1])
    rng = random.Random(a.seed)
    print("group\titem\tname\tkind\tsort\tstored")
    for g in sorted(pools):
        rows = sorted((q, *v) for (q, _), v in pools[g].items() if best[v[0]][1] == q)
        for q, _, name, kind, sort, value in rng.sample(rows, min(len(rows), a.per_group * 3)):
            print("\t".join([g, q, name, kind, sort, value]))


def ask(a):
    rows = [l.rstrip("\n").split("\t") for l in open(a.drawn, encoding="utf-8")][1:]
    lines = "".join(f"{question(r[0], r[2], r[4])}\nstart over\n" for r in rows)
    out = subprocess.run(a.chat, shell=True, input=lines, capture_output=True, text=True).stdout
    said, asked = {}, None
    for line in out.splitlines():
        if line.startswith("> "):
            asked = line[2:]
        elif asked and line and not line.startswith("peak memory"):
            said[asked] = (said.get(asked, "") + " " + line).strip()
    kept = {}
    print("group\titem\tname\tkind\tstored\treply")
    for r in rows:
        reply = said.get(question(r[0], r[2], r[4]), "")
        # A search that found nothing says so ("I found a page on X, but…", "I didn't find the answer…").
        stated = reply and not reply.startswith(("I don't know", "More than one", "I can't", "I found", "I looked", "I couldn't", "I didn't")) and "?" not in reply
        if stated and kept.get(r[0], 0) < a.per_group:
            kept[r[0]] = kept.get(r[0], 0) + 1
            print("\t".join([r[0], r[1], r[2], r[3], r[5], reply]))
    print(kept, file=sys.stderr)


def get(url):
    while True:
        try:
            body = urllib.request.urlopen(urllib.request.Request(url, headers={"User-Agent": AGENT}), timeout=60).read()
            time.sleep(1.5)
            return body
        except urllib.error.HTTPError as e:
            if e.code in (429, 503):
                wait = min(3600, max(1, int(e.headers.get("Retry-After", "60") or 60)))
                print(f"busy: waiting {wait} s", file=sys.stderr)
                time.sleep(wait)
                continue
            raise


def read(a):
    rows = [l.rstrip("\n").split("\t") for l in open(a.asked, encoding="utf-8")][1:]
    print("group\titem\tname\treply\tarticle\tinfobox\tlead")
    for r in rows:
        g, q = r[0], r[1]
        for _ in range(3):
            try:
                item = next(iter(json.loads(get(f"https://www.wikidata.org/wiki/Special:EntityData/{q}.json"))["entities"].values()))
                break
            except ValueError:
                time.sleep(5)
        title = item.get("sitelinks", {}).get("enwiki", {}).get("title", "")
        # A reply read online names its page: that page is the one to check it against.
        read_on = re.search(r"Wikipedia page on (.+?): ", r[5])
        if read_on and read_on.group(1) != title:
            print(f"{q}: read on {read_on.group(1)}, the item's article is {title}", file=sys.stderr)
            title = read_on.group(1)
        box, lead = "", ""
        if title:
            api = "https://en.wikipedia.org/w/api.php?" + urllib.parse.urlencode({"action": "parse", "page": title, "prop": "wikitext", "section": 0, "format": "json", "redirects": 1})
            text = json.loads(get(api)).get("parse", {}).get("wikitext", {}).get("*", "")
            fields = re.compile(rf"^\s*\|\s*(\w*(?:{FIELDS[g]})\w*)\s*=\s*(.+)$", re.I | re.M)
            box = " ¦ ".join(f"{m.group(1)}={m.group(2)[:200]}" for m in fields.finditer(text))
            body = re.sub(r"<ref[^>]*/>|<ref.*?</ref>", "", text, flags=re.S)
            body = body[body.find("'''"):] if "'''" in body else body
            sentences = re.split(r"(?<=[.!?])\s+", body)
            lead = " ¦ ".join(s.strip()[:300] for s in sentences[:12] if re.search(LEAD[g], s, re.I))[:1200]
        clean = lambda s: s.replace("\t", " ").replace("\n", " ")
        print("\t".join([g, q, r[2], r[5], title, clean(box), clean(lead)]), flush=True)


def main():
    p = argparse.ArgumentParser()
    s = p.add_subparsers(dest="cmd", required=True)
    d = s.add_parser("draw")
    d.add_argument("almanac")
    d.add_argument("--seed", type=int, required=True)
    d.add_argument("--per-group", type=int, default=60)
    d.add_argument("--exclude")
    d.add_argument("--group")
    d.add_argument("--born-from", type=int)
    k = s.add_parser("ask")
    k.add_argument("drawn")
    k.add_argument("--chat", required=True)
    k.add_argument("--per-group", type=int, default=60)
    r = s.add_parser("read")
    r.add_argument("asked")
    a = p.parse_args()
    {"draw": draw, "ask": ask, "read": read}[a.cmd](a)


if __name__ == "__main__":
    main()
