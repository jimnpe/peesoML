#!/usr/bin/env python3
"""Compares the holiday rules in data/understand/holidays.tsv with published calendars.

The other side is the Python package `holidays` (MIT), which this script only reads:
    pip download holidays --no-deps && unzip holidays-*.whl -d /some/dir
    python3 -I scripts/holiday_check.py /some/dir 2020 2035
Prints how many dates agree and every one that doesn't.
"""
import datetime
import subprocess
import sys

lib, first, last = sys.argv[1], int(sys.argv[2]), int(sys.argv[3])
sys.path.insert(0, lib)
import holidays  # noqa: E402

PUBLIC = {  # name here: part of the package's name, by country
    "US": ["Martin Luther King Jr. Day", "Washington's Birthday=Presidents' Day", "Memorial Day", "Juneteenth National Independence Day=Juneteenth", "Independence Day",
           "Labor Day", "Columbus Day", "Veterans Day", "Thanksgiving Day=Thanksgiving", "Christmas Day", "New Year's Day"],
    "CA": ["Good Friday", "Victoria Day", "Canada Day", "Labor Day", "Thanksgiving Day", "Christmas Day", "Boxing Day"],
    "GB": ["Good Friday", "May Day=Early May Bank Holiday", "Spring Bank Holiday", "Christmas Day", "Boxing Day", "Easter Monday", "Late Summer Bank Holiday=Summer Bank Holiday"],
    "IE": ["Saint Patrick's Day", "Easter Monday", "May Bank Holiday=Early May Bank Holiday", "August Bank Holiday", "Saint Stephen's Day"],
    "AU": ["Australia Day", "ANZAC Day", "Good Friday", "Boxing Day"],
    "NZ": ["Waitangi Day", "ANZAC Day=Anzac Day", "Labor Day=Labour Day", "Good Friday"],
    "FR": ["Easter Monday", "Labor Day", "Ascension Day", "Pentecost Monday=Whit Monday", "National Day=Bastille Day", "All Saints' Day", "Armistice Day"],
    "DE": ["Good Friday", "Easter Monday", "Labor Day", "Ascension Day", "Pentecost Monday=Whit Monday", "German Unity Day"],
    "IT": ["Republic Day", "Easter Monday", "Labor Day", "Epiphany"],
    "GR": ["Easter Monday", "Good Friday", "Labor Day"],
    "IN": ["Republic Day", "Independence Day", "Diwali", "Good Friday"],
    "MX": ["Independence Day", "Labor Day"], "BR": ["Independence Day", "Good Friday"], "FI": ["Independence Day"], "PL": ["National Independence Day=Independence Day", "Pentecost"],
    "RU": ["Christmas Day"], "CN": ["Chinese New Year"], "SG": ["Chinese New Year"], "ZA": ["Good Friday"],
    "IL": ["Rosh Hashanah", "Yom Kippur", "Sukkot", "Pesach", "Shavuot"],
    "TR": ["Eid al-Fitr", "Eid al-Adha"], "SA": ["Eid al-Fitr Holiday=Eid al-Fitr", "Eid al-Adha Holiday=Eid al-Adha"], "AE": ["Islamic New Year"], "MY": ["Diwali", "Eid al-Fitr"],
}
years = range(first, last + 1)
want = {}
for code, names in PUBLIC.items():
    cats = {"PUBLIC", "BANK"} if code == "GB" else None
    state = {"CA": "ON", "GB": "ENG", "AU": "NSW", "MY": "KUL"}.get(code)
    lang = {"IL": "en_US", "TR": "en_US", "SA": "en_US", "MY": "en_US"}.get(code, "en_US")
    for y in years:
        kw = {"years": y, "language": lang, "observed": False}
        if state:
            kw["subdiv"] = state
        have = holidays.country_holidays(code, **kw)
        for n in names:
            theirs, _, ours = n.partition("=")
            days = sorted(d for d, v in have.items() if any(p.split(" (")[0] == theirs or p == theirs for p in v.split("; ")))
            if days:
                want[(code, ours or theirs, y)] = days
lines = sorted({f"{c}\t{n}" for c, n, _ in want})
out = subprocess.run(["cargo", "run", "-q", "-p", "understand", "--example", "holidays", str(first), str(last)], input="\n".join(lines), capture_output=True, text=True, check=True).stdout
got, year = {}, {}
for line in out.splitlines():
    c, n, d = line.split("\t")
    y = year[(c, n)] = year.get((c, n), first - 1) + 1
    got[(c, n, y)] = d
same = off = 0
seen = {n for _, n, _ in want}
for k, days in sorted(want.items()):
    if got.get(k) in [str(d) for d in days[:1]]:
        same += 1
    else:
        off += 1
        ours = datetime.date.fromisoformat(got[k]) if got.get(k, "-") != "-" else None
        print(*k, "here:", ours, "published:", days[0])
print(f"{same} dates agree, {off} differ; {len(seen)} holidays in {len(PUBLIC)} countries, {first} to {last}")
for c, names in PUBLIC.items():
    for n in names:
        if not any(k[0] == c and k[1] == (n.partition('=')[2] or n) for k in want):
            print("not in the package under this name:", c, n)
