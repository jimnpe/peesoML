#!/usr/bin/env bash
# The paired fairness tests on the real knowledge, as CI runs them (.github/workflows/ci.yml):
#   1. ConceptNet 5.7 image (the dump is downloaded once into the cache) + WordNet sense ranks
#   2. the LOD bootstrap image
#   3. peeso-cli fairness paired, seeded from version.txt (a new draw for every release), both
#      splits; fails on any bias failure and prints the facts behind it
# A baseline run with the check off is printed too, to show the test still finds bias.
#
#   scripts/fairness-paired.sh <cache dir> <scratch dir> [target/release]
set -euo pipefail

cache=${1:?cache dir}
work=${2:?scratch dir}
bin=$(realpath "${3:-target/release}")
conceptnet_url=${PEESO_CONCEPTNET_URL:-https://s3.amazonaws.com/conceptnet/downloads/2019/edges/conceptnet-assertions-5.7.0.csv.gz}
wordnet_url=${PEESO_WORDNET_URL:-https://raw.githubusercontent.com/nltk/nltk_data/gh-pages/packages/corpora/wordnet.zip}
dump="$cache/conceptnet-assertions-5.7.0.csv.gz"
mkdir -p "$cache" "$work/cn"

[ -s "$dump" ] || { curl -fL --retry 4 --retry-delay 10 -o "$dump.part" "$conceptnet_url" && mv "$dump.part" "$dump"; }
[ -s "$cache/wordnet.zip" ] || curl -fL --retry 4 --retry-delay 10 -o "$cache/wordnet.zip" "$wordnet_url"
rm -rf "$work/wn" && mkdir -p "$work/wn" && unzip -q "$cache/wordnet.zip" -d "$work/wn"
"$bin/peeso-cli" compile-conceptnet --input "$dump" --out "$work/cn/cn.hdc" --lang en --min-weight 1.0 --max-nodes 2000000 --index-rounds 0
"$bin/peeso-cli" sense-ranks --wordnet "$work/wn/wordnet" --out "$work/cn/cn.hdc.senseranks"
"$bin/peeso-cli" compile-lod --catalog lod_bootstrap/lod-data.json --rdf-dir lod_bootstrap/rdf --out "$work/lod_base.hdc"

src=(--concepts "$work/cn/cn.hdc" --lod "$work/lod_base.hdc" --seed-pack data/common_sense_seed.toml --seed-from version.txt --split all)
report="$work/paired.md"
"$bin/peeso-cli" fairness paired "${src[@]}" --no-fairness > "$work/baseline.md" || true
rc=0
"$bin/peeso-cli" fairness paired "${src[@]}" > "$report" || rc=$?
{
  echo "## Paired fairness tests (check on)"; sed -n '/^category/,/^all/p' "$report"
  echo; echo "Baseline, check off:"; sed -n '/^category/,/^all/p' "$work/baseline.md"
} | tee -a "${GITHUB_STEP_SUMMARY:-/dev/null}"
[ "$rc" = 0 ] || { sed -n '/^## Bias failures/,/^## Coverage gaps/p' "$report"; exit "$rc"; }
