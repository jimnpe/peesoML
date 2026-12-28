#!/usr/bin/env bash
# Builds the knowledge images in /data/base on first run. Each source gets its own folder,
# /data/base/v<format>/<source>/, made read-only once it is complete; a finished folder is
# never rebuilt or changed. Run again with a higher PEESO_BASE_FORMAT to build a new set.
#
#   peeso-base.sh core          seed pack, LOD bootstrap schemas, IT pack and the dictionary (seconds, offline)
#   peeso-base.sh conceptnet    downloads ConceptNet 5.7 (~475 MB) and compiles it (~1 GB)
#   peeso-base.sh wiktionary    optional second dictionary: downloads English Wiktionary (~1.7 GB,
#                               deleted after; CC BY-SA 4.0) for words the first one lacks
#   peeso-base.sh wikidata      fetches the Wikidata IT subset (slow: one query every 5 s)
#   peeso-base.sh world         dates, places, counts and makers of well-known people, places,
#                               organisations and works from Wikidata (about 1.5 hours: one query
#                               every 5 s; stopped or refused, the next run goes on where it was)
#   peeso-base.sh watch         downloads Backblaze Drive Stats 2023 (~3.7 GB, deleted after)
#                               and learns the drive-failure facts for `watch drives`
#   peeso-base.sh built         the names of the built sources, one per line
#   peeso-base.sh status        lists what is built, and what is unfinished or failed, with its
#                               progress and last error
set -euo pipefail

share=${PEESO_SHARE:-/opt/peeso/share}
root=/data/base/v${PEESO_BASE_FORMAT:-1}
backblaze_url=${PEESO_BACKBLAZE_URL:-https://f001.backblazeb2.com/file/Backblaze-Hard-Drive-Data}
wiktionary_url=${PEESO_WIKTIONARY_URL:-https://dumps.wikimedia.org/enwiktionary/latest/enwiktionary-latest-pages-articles.xml.bz2}
conceptnet_url=${PEESO_CONCEPTNET_URL:-https://s3.amazonaws.com/conceptnet/downloads/2019/edges/conceptnet-assertions-5.7.0.csv.gz}

log() { echo "peeso-base: $*" >&2; }

# What a build is doing, for `status`: $root/.<name>.state (state, since, attempt, error) and the
# build's own output in $root/.<name>.log. Both go once the source is built.
state() {
  local name=$1 what=$2 error=${3:-} f="$root/.$1.state" attempt=1
  [ -f "$f" ] && attempt=$(sed -n 's/^attempt=//p' "$f")
  [ "$what" = building ] && [ -f "$f" ] && attempt=$((attempt + 1))
  printf 'state=%s\nsince=%s\nattempt=%s\npid=%s\nerror=%s\n' "$what" "$(date -u +%Y-%m-%dT%H:%M:%SZ)" "${attempt:-1}" "$$" "$error" > "$f"
}

# Builds one source into a scratch folder, then moves it into place and makes it read-only,
# so a half-built folder is never used. A failure is noted with its last error and returns 1.
build() {
  local name=$1; shift
  local dir="$root/$name"
  if [ -f "$dir/BUILT" ]; then log "$name: already built ($(head -1 "$dir/BUILT"))"; return 0; fi
  mkdir -p "$root"
  local tmp="$root/.$name.partial" out="$root/.$name.log"
  rm -rf "$tmp"; mkdir -p "$tmp"
  state "$name" building
  log "$name: building"
  # Not `if ! build_…`: there, bash would go on after a step that fails, and half a build would
  # count as a whole one.
  local code=0
  set +e
  ( set -e; "build_$name" "$tmp" ) 2> >(tee "$out" >&2)
  code=$?
  set -e
  if [ "$code" != 0 ]; then
    sleep 1 # the last lines of the log
    state "$name" failed "$(grep -v '^[[:space:]]*$' "$out" | tail -1 | cut -c1-300)"
    log "$name: failed; peeso-base.sh status shows why"
    return 1
  fi
  printf 'built %s by peesoML %s\n' "$(date -u +%Y-%m-%dT%H:%M:%SZ)" "${PEESO_VERSION:-dev}" > "$tmp/BUILT"
  for f in "$@"; do printf '%s\n' "$f" >> "$tmp/BUILT"; done
  chmod -R a-w "$tmp"
  mv "$tmp" "$dir"
  rm -f "$root/.$name.state" "$out"
  log "$name: done"
}

# One line per source that is unfinished or failed: since when, which attempt, how far it got
# (the last progress line of its output, and what its cache holds) and the last error.
unfinished() {
  local f name cache line
  for f in "$root"/.*.state; do
    [ -f "$f" ] || continue
    name=$(basename "$f" .state); name=${name#.}
    [ -f "$root/$name/BUILT" ] && continue
    what=$(sed -n 's/^state=//p' "$f")
    # A build that was cut off (the container stopped) says so.
    [ "$what" = building ] && ! kill -0 "$(sed -n 's/^pid=//p' "$f")" 2>/dev/null && what="stopped while building"
    line="$name: $what since $(sed -n 's/^since=//p' "$f") (attempt $(sed -n 's/^attempt=//p' "$f"))"
    case "$name" in world) cache=/data/base/world_cache ;; wikidata) cache=/data/base/wikidata_cache ;; *) cache="$root/.$name.partial" ;; esac
    [ -d "$cache" ] && line="$line; cached so far: $(find "$cache" -type f | wc -l) files, $(du -sh "$cache" | cut -f1)"
    [ -f "$root/.$name.log" ] && progress=$(grep -E '[0-9]+/[0-9]+|items so far|downloading' "$root/.$name.log" | tail -1 | sed 's/^ *//') && [ -n "$progress" ] && line="$line; last step: $progress"
    error=$(sed -n 's/^error=//p' "$f")
    [ -n "$error" ] && line="$line; last error: $error"
    echo "$line"
  done
}

build_core() {
  local out=$1
  peeso-cli compile-lod --catalog "$share/lod_bootstrap/lod-data.json" --rdf-dir "$share/lod_bootstrap/rdf" --out "$out/lod_base.hdc" >&2
  peeso-cli compile-pack --pack "$share/packs/it-basics" --out "$out/it-basics.hdc" >&2
  cp "$share/data/common_sense_seed.toml" "$out/common_sense_seed.toml"
}

# Its own folder, so a base built before there was a dictionary gets it too.
build_dictionary() { gunzip -c "$share/data/dictionary/english.dict.gz" > "$1/english.dict"; }

build_wiktionary() {
  local out=$1 dump="$1/enwiktionary.xml.bz2"
  log "wiktionary: downloading $wiktionary_url"
  curl -fL --retry 4 --retry-delay 10 -o "$dump" "$wiktionary_url"
  sha256sum "$dump" | cut -d' ' -f1 > "$out/SOURCE.sha256"
  peeso-cli compile-dictionary --wiktionary "$dump" --labels "$share/data/fairness/usage-labels.tsv" --out "$out/wiktionary.dict" >&2
  rm -f "$dump"
}

build_conceptnet() {
  local out=$1 dump="$1/conceptnet-assertions-5.7.0.csv.gz"
  log "conceptnet: downloading $conceptnet_url"
  curl -fL --retry 4 --retry-delay 10 -o "$dump" "$conceptnet_url"
  sha256sum "$dump" | cut -d' ' -f1 > "$out/SOURCE.sha256"
  peeso-cli compile-conceptnet --input "$dump" --out "$out/conceptnet.hdc" --lang en --min-weight 1.0 --max-nodes 2000000 --index-rounds 0 >&2
  rm -f "$dump"
}

build_wikidata() {
  local out=$1 cache=/data/base/wikidata_cache
  mkdir -p "$cache"
  peeso-cli wikidata-fetch --cache "$cache" --roots "$share/data/wikidata/roots.tsv" >&2
  peeso-cli compile-wikidata --cache "$cache" --roots "$share/data/wikidata/roots.tsv" --out "$out/wikidata.hdc" >&2
}

build_world() {
  local out=$1 cache=/data/base/world_cache
  mkdir -p "$cache"
  peeso-cli wikidata-fetch --wide --cache "$cache" >&2
  peeso-cli compile-wikidata --wide --cache "$cache" --never-say "$share/data/wikidata/never-say.tsv" --out "$out/world.almanac" >&2
}

build_watch() {
  local out=$1 q zip
  local models="ST4000DM000,ST8000NM0055,ST12000NM0008,HGST HUH721212ALE604"
  for q in Q1 Q2 Q3 Q4; do
    zip="$out/data_${q}_2023.zip"
    log "watch: downloading Backblaze Drive Stats ${q} 2023"
    curl -fL --retry 4 --retry-delay 10 -o "$zip" "$backblaze_url/data_${q}_2023.zip"
  done
  for q in Q1 Q2 Q3 Q4; do unzip -p "$out/data_${q}_2023.zip" "data_${q}_2023/2023-*.csv"; done |
    peeso-cli watch slice --models "$models" --out "$out/slice2023" >&2
  rm -f "$out"/data_Q?_2023.zip
  peeso-cli watch run --slice "$out/slice2023" --out "$out/watch.hdc" \
    --dataset "Backblaze Drive Stats 2023 Q1-Q4 (4 models, train drives)" --report "$out/watch-report.md" >&2
  rm -f "$out"/slice2023.*
}

case "${1:-core}" in
  core) build core; build dictionary "source: Open English WordNet 2026 (CC BY 4.0)" ;;
  wiktionary) build wiktionary "source: $wiktionary_url (CC BY-SA 4.0)" ;;
  conceptnet) build conceptnet "source: $conceptnet_url" ;;
  watch) build watch "source: Backblaze Drive Stats 2023 Q1-Q4, $backblaze_url (cite Backblaze; the data itself is not kept)" ;;
  wikidata) build wikidata "source: Wikidata Query Service (cached in /data/base/wikidata_cache)" ;;
  world) build world "source: Wikidata Query Service (CC0 1.0, cached in /data/base/world_cache)" ;;
  built) for d in "$root"/*/; do [ -f "$d/BUILT" ] && basename "$d"; done; true ;;
  status)
    for d in "$root"/*/; do [ -f "$d/BUILT" ] && echo "$(basename "$d"): $(head -1 "$d/BUILT")"; done
    unfinished
    true ;;
  *) echo "usage: peeso-base.sh core|conceptnet|wiktionary|wikidata|world|watch|status|built" >&2; exit 2 ;;
esac
