#!/usr/bin/env bash
# Memory budgets, checked in CI on the knowledge the container builds on first run (seed
# pack, LOD bootstrap schemas, IT pack). Full knowledge (ConceptNet, Wikidata) is measured by
# bench/2026-12-19-tiers instead; its data is too big for CI.
#
#   answering (chat over the 200 bench questions)    <= 256 MB peak RSS
#   building the first-run base (compile-lod, compile-pack)   <= 256 MB each
#
# Usage: scripts/check-memory-budgets.sh [target-dir]
set -euo pipefail
dir="${1:-target/release}"
budget_kb=$((256 * 1024))
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
fail=0

peak() { # label, command...  -> runs it, prints and checks its peak RSS
  local label=$1; shift
  # Peak RSS of the command (and its children), from getrusage, in kB.
  python3 -c 'import resource,subprocess,sys; r=subprocess.call(sys.argv[2:]); open(sys.argv[1],"w").write(str(resource.getrusage(resource.RUSAGE_CHILDREN).ru_maxrss)); sys.exit(r)' \
    "$tmp/rss" "$@" > "$tmp/out" 2> "$tmp/err" || { echo "$label: failed"; cat "$tmp/err"; exit 1; }
  local kb; kb=$(tail -1 "$tmp/rss")
  printf '%-40s %6d MB peak (budget %d MB)\n' "$label" $((kb / 1024)) $((budget_kb / 1024))
  [ "$kb" -le "$budget_kb" ] || fail=1
}

peak "compile-lod (bootstrap schemas)" "$dir/peeso-cli" compile-lod --catalog lod_bootstrap/lod-data.json --rdf-dir lod_bootstrap/rdf --out "$tmp/lod_base.hdc"
peak "compile-pack (IT pack)" "$dir/peeso-cli" compile-pack --pack packs/it-basics --out "$tmp/it-basics.hdc"
peak "chat, 200 questions" sh -c "'$dir/peeso-cli' chat --lod '$tmp/lod_base.hdc' --pack '$tmp/it-basics.hdc' --seed data/common_sense_seed.toml --templates data/answer.lang --personal '$tmp/personal.hdc' < bench/2026-12-19-tiers/questions/q200.txt"
grep -q "blocking unwanted connections" "$tmp/out" || { echo "chat gave no answer from the IT pack"; exit 1; }
[ "$fail" = 0 ] || { echo "a memory budget was exceeded"; exit 1; }
echo "memory budgets passed"
