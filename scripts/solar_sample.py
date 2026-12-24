#!/usr/bin/env python3
"""Draws 50 facts from the solar images for a person to read (dataset checklist, "Correctness").

    python3 -I scripts/solar_sample.py --seed 20270201 solar-wikidata.hdc solar-usgs.hdc > sample.md

Half are links and half numbers, spread evenly over the images. Only the sidecars are read, plus
each image's edge table for the targets.
"""
import argparse
import random
import struct


def load(image):
    names, by_id = [], {}
    for line in open(image + ".names", encoding="utf-8"):
        cid, _, label = line.rstrip("\n").split("\t")
        by_id[int(cid)] = label
        names.append(label)
    raw = open(image, "rb").read()
    nodes, edges, _, meta_at, edges_at = struct.unpack_from("<5Q", raw, 16)
    relations = open(image + ".relations", encoding="utf-8").read().splitlines()
    credits = open(image + ".edgecredits", encoding="utf-8").read().splitlines()
    assert len(names) == nodes and len(relations) == edges == len(credits)
    links = []
    for n in range(nodes):
        start, count = struct.unpack_from("<IH", raw, meta_at + n * 32 + 8)
        for e in range(start, start + count):
            target = struct.unpack_from("<I", raw, edges_at + e * 8)[0]
            if relations[e] != "Synonym":
                links.append((names[n], relations[e], names[target], credits[e]))
    numbers = []
    for line in open(image + ".numbers", encoding="utf-8"):
        cid, measure, value, unit, credit = line.rstrip("\n").split("\t")
        numbers.append((by_id[int(cid)], measure, f"{float(value):g} {unit}", credit))
    return links, numbers


def main():
    p = argparse.ArgumentParser()
    p.add_argument("--seed", type=int, required=True)
    p.add_argument("images", nargs="+")
    a = p.parse_args()
    rng = random.Random(a.seed)
    print(f"# 50 random facts from the solar graph (seed {a.seed})\n\n| Thing | Fact | Value | Credit |\n|---|---|---|---|")
    left = 50
    pools = [pool for image in a.images for pool in load(image)]
    for i, pool in enumerate(pools):
        n = left // (len(pools) - i)
        left -= n
        for row in rng.sample(pool, n):
            print("| " + " | ".join(c.replace("|", "/") for c in row) + " |")


main()
