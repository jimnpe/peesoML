#!/usr/bin/env bash
# The full anti-cheat run, as CI does it (.github/workflows/anti-cheat-full.yml):
#   1. ConceptNet 5.7 image (the dump is downloaded once into the cache)
#   2. the training corpus: 97 nonfiction Gutenberg books (fetched once into the cache)
#   3. encode + train (wonder learn) in a scratch copy
#   4. a local copy of the 48 anti-cheat pool books (fetched once into the cache)
#   5. scripts/anticheat_ci.py full: anti_cheat/run.py, then the comparison with the logged levels
# Prints how long each step took (also into $GITHUB_STEP_SUMMARY when set).
#
#   scripts/anticheat-full.sh <cache dir> <scratch dir> [target/release]
set -euo pipefail

cache=${1:?cache dir}
work=${2:?scratch dir}
bin=$(realpath "${3:-target/release}")
root=$(cd "$(dirname "$0")/.." && pwd)
books=97
conceptnet_url=${PEESO_CONCEPTNET_URL:-https://s3.amazonaws.com/conceptnet/downloads/2019/edges/conceptnet-assertions-5.7.0.csv.gz}
dump="$cache/conceptnet-assertions-5.7.0.csv.gz"
mkdir -p "$cache" "$work"
times="$work/times.md"
printf '| step | seconds |\n|---|---|\n' > "$times"

step() {
  local name=$1; shift
  echo "::group::$name"
  local t0=$SECONDS rc=0
  "$@" || rc=$?
  echo "::endgroup::"
  printf '| %s | %d |\n' "$name" $((SECONDS - t0)) | tee -a "$times"
  return "$rc"
}

conceptnet() {
  [ -s "$dump" ] || curl -fL --retry 4 --retry-delay 10 -o "$dump.part" "$conceptnet_url"
  [ -s "$dump" ] || mv "$dump.part" "$dump"
  rm -rf "$work/cn"; mkdir -p "$work/cn"
  "$bin/peeso-cli" compile-conceptnet --input "$dump" --out "$work/cn/cn.hdc" --index-rounds 0
}

fetched() { awk -F'\t' '$2 == "fetched"' "$cache/wonder_fetch/manifest.tsv" 2>/dev/null | wc -l; }

corpus() {
  # `wonder fetch --limit N` processes N books it has not finished yet, so ask only for the
  # ones still missing; on a cache hit this fetches nothing.
  local have last=-1
  while have=$(fetched); [ "$have" -lt "$books" ] && [ "$have" -ne "$last" ]; do
    last=$have
    "$bin/wonder" fetch --data-dir "$cache/wonder_fetch" --nonfiction --limit $((books - have))
  done
  echo "corpus: $(fetched) books fetched"
  [ "$(fetched)" -ge "$books" ]
}

train() {
  rm -rf "$work/data"
  cp -r "$cache/wonder_fetch" "$work/data"   # encode deletes the spool, so work on a copy
  "$bin/wonder" encode --data-dir "$work/data" --concepts "$work/cn/cn.hdc"
  "$bin/wonder" learn --data-dir "$work/data" --concepts "$work/cn/cn.hdc"
}

step "ConceptNet image" conceptnet
step "training corpus ($books books)" corpus
step "encode + train" train
step "pool books (local copy)" "$root/scripts/anticheat-pool-mirror.sh" "$cache/pool_mirror"
status=0
step "anti_cheat/run.py + comparison" python3 -B "$root/scripts/anticheat_ci.py" full --wonder "$bin/wonder" \
  --concepts "$work/cn/cn.hdc" --train-data "$work/data" --local-mirror "$cache/pool_mirror" || status=$?
[ -z "${GITHUB_STEP_SUMMARY:-}" ] || { echo "### Anti-cheat full run times"; cat "$times"; } >> "$GITHUB_STEP_SUMMARY"
exit "$status"
