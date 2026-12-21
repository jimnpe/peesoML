#!/usr/bin/env bash
# Copies the 48 anti-cheat pool books (anti_cheat/pool.txt) from the official Gutenberg mirror
# into a local mirror tree (same layout: 1/2/3/4/12345/12345-0.txt), for
# `anti_cheat/run.py --local-mirror`. Books already there are skipped, so a cached copy costs
# nothing. One request at a time, at least 2 s apart, as wonder fetch does.
#
#   scripts/anticheat-pool-mirror.sh <dir> [mirror URL]
set -euo pipefail
out=${1:?dir}
mirror=${2:-https://gutenberg.pglaf.org}
root=$(cd "$(dirname "$0")/.." && pwd)
ua="peesoML anti-cheat CI (https://github.com/jimnpe/peesoML)"

dir_of() {  # mirror_dir in crates/wonder/src/fetch/source.rs
  local id=$1 prefix=${1%?}
  [ -n "$prefix" ] || { echo "0/$id"; return; }
  echo "$(echo "$prefix" | sed 's/./&\//g')$id"
}

got=0 missing=0
while read -r id; do
  d=$(dir_of "$id")
  have=
  for name in "$id-0.txt" "$id.txt" "$id-8.txt"; do [ -s "$out/$d/$name" ] && have=1; done
  if [ -n "$have" ]; then got=$((got + 1)); continue; fi
  mkdir -p "$out/$d"
  ok=
  for name in "$id-0.txt" "$id.txt" "$id-8.txt"; do
    sleep 2
    if curl -fs -A "$ua" --retry 3 --retry-delay 5 -o "$out/$d/$name.part" "$mirror/$d/$name"; then
      mv "$out/$d/$name.part" "$out/$d/$name"; ok=1; break
    fi
    rm -f "$out/$d/$name.part"
  done
  if [ -n "$ok" ]; then got=$((got + 1)); else missing=$((missing + 1)); echo "no text file for $id" >&2; fi
done < <(sed 's/#.*//; s/[[:space:]]//g; /^$/d' "$root/anti_cheat/pool.txt")
echo "pool mirror: $got books, $missing missing"
