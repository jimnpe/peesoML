#!/usr/bin/env python3
"""Check founding dates that peeso states against the English Wikipedia article (held-out, scored once).

    founding_check.py draw  world.almanac --seed N --per-group 38 --exclude used_ids.txt > drawn.tsv
    founding_check.py ask   drawn.tsv --chat "bash hc.sh" > asked.tsv      (peeso's own replies)
    founding_check.py read  asked.tsv --cache dir > read.tsv               (Wikidata item, then the article)

`draw` takes items at random within each group (companies, bands, places, others) from those whose
founding is told ("founded", "formed" or "established"), several times more than needed; `ask`
keeps the replies that state a date; `read` fetches the item through the single-item address that
Wikidata's robots.txt allows, takes its English Wikipedia page, and copies the infobox lines and
lead sentences that give a year, for a person to mark. Requests go one at a time, with a pause,
and wait as long as a site asks after "too many requests"."""
import argparse
import json
import random
import re
import subprocess
import sys
import time
import urllib.parse
import urllib.request

AGENT = "peesoML-founding-check/0.1 (https://github.com/jimnpe/peesoML)"
VERBS = {"founded": "founded", "formed": "formed", "established": "established"}
COMPANY = {"business", "company", "enterprise", "corporation", "manufacturer", "airline", "conglomerate", "bank", "publisher", "retailer", "brand", "subsidiary", "developer", "studio", "label", "carrier", "chain", "firm", "maker", "operator", "producer"}
AREA = {"county", "district", "province", "region", "department", "oblast", "park", "reserve", "territory", "colony", "parish", "powiat", "prefecture", "state", "area", "governorate", "canton", "voivodeship", "raion", "krai", "okrug", "division", "unit", "zone", "republic", "island", "islands"}


def group(kind, sort, has_place):
    words = set(re.split(r"[ /]", kind.lower().split(" of ")[0].split(" in ")[0]))
    if words & {"band", "group", "duo", "trio", "quartet", "orchestra", "ensemble"}:
        return "bands"
    if words & COMPANY:
        return "companies"
    if has_place and words & AREA:
        return "places"
    return "others"


def draw(a):
    used = set(open(a.exclude).read().split()) if a.exclude else set()
    best, pool = {}, {}
    for line in open(a.almanac, encoding="utf-8"):
        f = line.rstrip("\n").split("\t")
        if len(f) < 7 or f[1] != "=":
            continue
        links = int(f[3])
        if links > best.get(f[0], (0, ""))[0]:
            best[f[0]] = (links, f[2])
        fo = [c for c in f[7:] if c.startswith("founded|")]
        if not fo or f[6] not in VERBS or f[2] in used:
            continue
        pool[f[2]] = (f[0], f[4], f[5], f[6], fo[0].split("|")[1], any(c.startswith("in|") for c in f[7:]))
    groups = {}
    for q, (k, name, kind, sort, value, place) in pool.items():
        if best[k][1] == q:  # the best known of its name: the one peeso answers about
            groups.setdefault(group(kind, sort, place), []).append((q, name, kind, sort, value))
    rng = random.Random(a.seed)
    print("group\titem\tname\tkind\tsort\tstored")
    for g in sorted(groups):
        for row in rng.sample(sorted(groups[g]), min(len(groups[g]), a.per_group * 3)):
            print("\t".join([g, *row]))


def ask(a):
    rows = [l.rstrip("\n").split("\t") for l in open(a.drawn, encoding="utf-8")][1:]
    lines = "".join(f"When was {r[2]} {VERBS[r[4]]}?\nstart over\n" for r in rows)
    out = subprocess.run(a.chat, shell=True, input=lines, capture_output=True, text=True).stdout
    said, asked = {}, None
    for line in out.splitlines():
        if line.startswith("> "):
            asked = line[2:]
        elif asked and line and not line.startswith("peak memory"):
            said[asked] = (said.get(asked, "") + " " + line).strip()
    print("group\titem\tname\tkind\tstored\treply")
    for r in rows:
        print("\t".join([r[0], r[1], r[2], r[3], r[5], said.get(f"When was {r[2]} {VERBS[r[4]]}?", "")]))


def get(url):
    while True:
        try:
            req = urllib.request.Request(url, headers={"User-Agent": AGENT})
            body = urllib.request.urlopen(req, timeout=60).read()
            time.sleep(1.5)
            return body
        except urllib.error.HTTPError as e:
            if e.code in (429, 503):
                wait = min(3600, max(1, int(e.headers.get("Retry-After", "60") or 60)))
                print(f"busy: waiting {wait} s", file=sys.stderr)
                time.sleep(wait)
                continue
            raise


FIELDS = re.compile(r"^\s*\|\s*(founded|founding|formed|established|establishment|foundation|years[_ ]active|origin|inception|incorporated|created|date|founded_date|established_date|formation)\w*\s*=\s*(.+)$", re.I | re.M)


def read(a):
    rows = [l.rstrip("\n").split("\t") for l in open(a.asked, encoding="utf-8")][1:]
    print("group\titem\tname\treply\tarticle\tinfobox\tlead")
    for r in rows:
        q = r[1]
        item = json.loads(get(f"https://www.wikidata.org/wiki/Special:EntityData/{q}.json"))["entities"]
        item = next(iter(item.values()))
        title = item.get("sitelinks", {}).get("enwiki", {}).get("title", "")
        box, lead = "", ""
        if title:
            api = "https://en.wikipedia.org/w/api.php?" + urllib.parse.urlencode({"action": "parse", "page": title, "prop": "wikitext", "section": 0, "format": "json", "redirects": 1})
            text = json.loads(get(api)).get("parse", {}).get("wikitext", {}).get("*", "")
            box = " ¦ ".join(f"{m.group(1)}={m.group(2)[:160]}" for m in FIELDS.finditer(text))
            body = re.sub(r"\{\{[^{}]*\}\}", "", re.sub(r"\{\{[^{}]*\}\}", "", text))
            sentences = re.split(r"(?<=[.!?])\s+", re.sub(r"<ref[^>]*/>|<ref.*?</ref>", "", body, flags=re.S))
            lead = " ¦ ".join(s.strip()[:220] for s in sentences if re.search(r"\b1[0-9]{3}\b|\b20[0-2][0-9]\b", s) and re.search(r"found|form|establish|incorporat|creat|start|began|organi[sz]", s, re.I))[:900]
        print("\t".join([r[0], q, r[2], r[5], title, box.replace("\t", " ").replace("\n", " "), lead.replace("\t", " ").replace("\n", " ")]), flush=True)


def main():
    p = argparse.ArgumentParser()
    s = p.add_subparsers(dest="cmd", required=True)
    d = s.add_parser("draw")
    d.add_argument("almanac")
    d.add_argument("--seed", type=int, required=True)
    d.add_argument("--per-group", type=int, default=38)
    d.add_argument("--exclude")
    k = s.add_parser("ask")
    k.add_argument("drawn")
    k.add_argument("--chat", required=True)
    r = s.add_parser("read")
    r.add_argument("asked")
    a = p.parse_args()
    {"draw": draw, "ask": ask, "read": read}[a.cmd](a)


if __name__ == "__main__":
    main()
