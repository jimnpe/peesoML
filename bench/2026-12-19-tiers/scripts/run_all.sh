#!/usr/bin/env bash
# Re-runs the 2026-12-19 tiers benchmark. Set CN, WD, LOD, PACK to the images (ConceptNet,
# Wikidata, LOD, IT pack), OUT for results and WORK for scratch; run from the repo root as
# root after `cargo build --release`. Tiers on full knowledge (B-tiers) take minutes per
# question, so they run 3 questions, cold only, capped at 25 minutes (CAP).
set -eu
here=$(cd "$(dirname "$0")" && pwd); qs=$here/../questions
: "${CN:?}" "${WD:?}" "${LOD:?}" "${PACK:?}" "${OUT:?}" "${WORK:?}"
B=$PWD/target/release/peeso-cli; S=$PWD/data/common_sense_seed.toml
$B compile-base --seed "$S" --out "$WORK/base.hdc"
for q in q200 chat50; do
  "$here/suite.sh" A-tiers-$q run "$qs/$q.txt" -- $B run --base "$WORK/base.hdc" --lod "$WD" --lod "$LOD" --personal PERS --seed "$S"
  "$here/suite.sh" A-mmap-$q chat "$qs/$q.txt" -- $B chat --echo --concepts "$WD" --lod "$LOD" --seed "$S" --personal PERS
  "$here/suite.sh" B-mmap-$q chat "$qs/$q.txt" -- $B chat --echo --inherit --concepts "$CN" --wikidata "$WD" --lod "$LOD" --seed "$S" --pack "$PACK" --personal PERS
done
CAP=${CAP:-1500} "$here/suite.sh" B-tiers-q3 run "$qs/q3.txt" -- $B run --base "$WORK/base.hdc" --lod "$CN" --lod "$WD" --lod "$LOD" --personal PERS --seed "$S" || true
python3 -I "$here/summary.py" "$OUT"
