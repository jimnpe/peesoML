#!/usr/bin/env python3
"""The quarterly checklist for data/crisis/lines.tsv, as Markdown: every helpline with its source and
the date it was last checked. .github/workflows/helplines.yml turns it into an issue.

  scripts/helplines_check.py [--today YYYY-MM-DD]
"""
import argparse
import datetime
import pathlib

LINES = pathlib.Path(__file__).resolve().parent.parent / "data/crisis/lines.tsv"


def main():
    args = argparse.ArgumentParser()
    args.add_argument("--today", type=datetime.date.fromisoformat, default=datetime.date.today())
    today = args.parse_args().today
    print("A wrong number here can do harm. Open each source, compare the number, the hours and the emergency")
    print("number, correct the row in `data/crisis/lines.tsv`, and set its last column to the day you checked it.")
    print("Also check that befrienders.org still lists helplines by country.\n")
    for line in LINES.read_text(encoding="utf-8").splitlines():
        if line and not line.startswith("#"):
            code, kind, country, _, what, emergency, sources, checked = line.split("\t")
            days = (today - datetime.date.fromisoformat(checked)).days
            where = f"**{country}**: {what}. Emergency: {emergency}" if kind == "suicide" else f"**{code}, {kind}**: {what}"
            print(f"- [ ] {where}. Last checked {checked}, {days} days ago. Source: {' '.join(sources.split())}")


if __name__ == "__main__":
    main()
