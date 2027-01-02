#!/usr/bin/env bash
# peesoML container entrypoint.
#
#   serve              (default) check the base is built, then stay up for `docker exec`, and with
#                      PEESO_API=on answer chat apps on port 8717 (see peeso-cli serve --api);
#                      PEESO_API_SOURCE_LINE=when-needed|always|never says when a reply
#                      ends with its source (on and off still work: always and never)
#   build-base <what>  core | conceptnet | wiktionary | wikidata | world | status   (see peeso-base.sh)
#
# A Wiktionary dictionary that an older version built is built again by `serve`, in the background
# (about 1.7 GB to download, unless the download was kept). The old one answers until then; the API
# then restarts to use the new. PEESO_KEEP_WIKTIONARY=off (default on) keeps no download.
#   chat [flags]       ask questions, with every built knowledge image and your personal layer
#   missed <cmd>       list, label, ignore, delete or export the questions it couldn't answer
#   report <cmd>       list, show or delete the reports made with "report this" (asks for the API key)
#   think              think about the questions chat (--think) put off, e.g. from a nightly job
#   setup              your country, and whether a crisis may look it up (--country, --crisis-lookup)
#   account <cmd>      accounts and their API keys (account apikey create|list|revoke); also device
#   memory <cmd>       see, search, edit and delete what it knows about you, and what it read online
#   online log         every web search it made for you
#   alias <cmd>        list or delete the words of yours it has learned
#   fairness <cmd>     list, show, approve or reject "that's not right" flags (see peeso-cli fairness)
#   watch drives       check this machine's disks (needs read-only device access and SYS_RAWIO)
#   maintenance flush  for backups: finish writing, sync /data/users and /data/config to disk, pause
#                      writes, and print the pause's id; for 15 minutes at most (PEESO_BACKUP_PAUSE, or --for 30m)
#   maintenance resume <id>   writes go on; fails when the pause was over before, so the copy may be bad
#   audit              updates, rollbacks, backup pauses and personal-memory changes
#   health | version | flags
#   <anything else>    passed to peeso-cli as is; name every file it needs in full, because the
#                      working directory, /data, has none of the program's own files
#
# PEESO_WORLD, for the people, places, dates and counts from Wikidata (`build-base world`):
#   on    `serve` builds them in the background when they aren't there yet, and chat uses them
#   off   chat doesn't use them, even when they are built
#   unset chat uses them when they are built
#
# PEESO_SEARCH, for a question it can't answer, in `chat` and the API:
#   off    (default) "I don't know"; nothing is looked up
#   ask    "Would you like me to research it?"; a yes looks it up on Wikipedia and ArchWiki
#   always looked up without asking
# Only the name of the thing asked about is sent, never the question or anything about you.
# PEESO_THINK=on (default off): what it can't answer waits for `think`, and the answer comes in a
# later conversation.
#
# PEESO_MISSED=on (default off): the API also keeps the questions it can't answer, for `missed`.
# PEESO_REPORT_DAYS (default 30): how long a report made with "report this" is kept; 0 keeps it.
#
# With PEESO_API=on each account's memory is /data/users/<account>. The commands here use the one
# of PEESO_USER: `docker exec -e PEESO_USER=<account> …` reaches the same memory.
set -euo pipefail

# Where every command finds out that a backup is being made. Not in /data/users or /data/config, so a
# backup of those never holds a pause.
export PEESO_MAINTENANCE=${PEESO_MAINTENANCE-/data/logs/maintenance}

root=/data/base/v${PEESO_BASE_FORMAT:-1}
user_dir=/data/users/${PEESO_USER:-default}
personal=$user_dir/personal.hdc
accounts=(--accounts /data/config/accounts.json --terms "${PEESO_SHARE:-/opt/peeso/share}/data/terms")

# The chat flags for every knowledge image that is fully built.
flags() {
  # Comes with the image, so it is never out of date; before Wiktionary, whose meanings follow it.
  local f=(--dictionary "${PEESO_SHARE:-/opt/peeso/share}/data/dictionary/computing.dict") d
  for d in "$root"/*/; do
    [ -f "$d/BUILT" ] || continue
    [ -f "$d/conceptnet.hdc" ] && f+=(--concepts "$d/conceptnet.hdc")
    [ -f "$d/wikidata.hdc" ] && f+=(--wikidata "$d/wikidata.hdc")
    [ -f "$d/world.almanac" ] && [ "${PEESO_WORLD:-}" != off ] && f+=(--almanac "$d/world.almanac")
    [ -f "$d/lod_base.hdc" ] && f+=(--lod "$d/lod_base.hdc")
    [ -f "$d/it-basics.hdc" ] && f+=(--pack "$d/it-basics.hdc")
    # In name order, so the core dictionary comes before Wiktionary.
    [ -f "$d/english.dict" ] && f+=(--dictionary "$d/english.dict")
    [ -f "$d/wiktionary.dict" ] && f+=(--dictionary "$d/wiktionary.dict")
    [ -f "$d/common_sense_seed.toml" ] && f+=(--seed "$d/common_sense_seed.toml")
  done
  f+=(--templates "${PEESO_SHARE:-/opt/peeso/share}/data/answer.lang")
  # The fairness check: shipped lists and usage table; review decisions are kept with the config.
  f+=(--fairness-dir "${PEESO_SHARE:-/opt/peeso/share}/data/fairness" --reviewed /data/config/fairness.reviewed.tsv)
  # Content lists for the content gate (and the conversational engine's lists, off by default);
  # accounts and their 18+ confirmations are kept with the config.
  f+=(--data "${PEESO_SHARE:-/opt/peeso/share}/data" --accounts /data/config/accounts.json)
  echo "${f[@]}"
}

# What to do with a question it can't answer. Not part of `flags`: the health check looks nothing up.
switches() {
  case "${PEESO_SEARCH:-off}" in
    off | "") ;;
    ask) echo --search ;;
    always) echo --search-always ;;
    *) echo "peesoML: PEESO_SEARCH is off, ask or always, not \"$PEESO_SEARCH\"; nothing will be looked up." >&2 ;;
  esac
  case "${PEESO_THINK:-off}" in
    off | "") ;;
    on) echo --think ;;
    *) echo "peesoML: PEESO_THINK is on or off, not \"$PEESO_THINK\"; it stays off." >&2 ;;
  esac
}

# How long reports are kept.
days() {
  case "${PEESO_REPORT_DAYS:-}" in
    "") ;;
    *[!0-9]*) echo "peesoML: PEESO_REPORT_DAYS is a number of days, not \"$PEESO_REPORT_DAYS\"; reports are kept for 30." >&2 ;;
    *) echo --report-days "$PEESO_REPORT_DAYS" ;;
  esac
}

need_base() {
  if [ ! -f "$root/core/BUILT" ]; then
    echo "peesoML: the knowledge base is not built yet. Run: docker compose run --rm peeso-base" >&2
    exit 1
  fi
}

# The world build in the background: a stopped download tries again by itself, after 1 minute,
# then twice as long each time up to an hour, going on where it was. `peeso-base.sh status`
# shows how far it got and the last error.
retry() {
  local what=$1 wait=60
  until peeso-base.sh "$what"; do
    echo "peesoML: the $what build stopped; trying again in $((wait / 60)) min (peeso-base.sh status shows why)" >&2
    sleep "$wait"
    wait=$((wait * 2 > 3600 ? 3600 : wait * 2))
  done
}

cmd=${1:-serve}; [ $# -gt 0 ] && shift
case "$cmd" in
  serve)
    [ -f "$root/core/BUILT" ] && [ -f "$root/dictionary/BUILT" ] || peeso-base.sh core
    mkdir -p "$user_dir"
    echo "peesoML ${PEESO_VERSION:-dev} ready. Built: $(peeso-base.sh built | tr '\n' ' ')"
    echo "Ask with: docker exec -it peeso peeso-entrypoint.sh chat"
    if [ "${PEESO_WORLD:-}" = on ] && [ ! -f "$root/world/BUILT" ]; then
      echo "Fetching people, places, dates and counts from Wikidata in the background (about 1.5 hours)."
      retry world &
    fi
    [ "${PEESO_KEEP_WIKTIONARY:-on}" != off ] || rm -f /data/base/wiktionary_cache/enwiktionary.xml.bz2 /data/base/wiktionary_cache/enwiktionary.xml.bz2.sha1
    stale=$(peeso-base.sh stale)
    [ -z "$stale" ] || echo "peesoML: the $stale dictionary was built by an older version; building it again in the background (about 1.7 GB to download, unless it was kept)."
    # From the start, so the first `maintenance flush` already waits for every command.
    { mkdir -p "$PEESO_MAINTENANCE" && : >>"$PEESO_MAINTENANCE/door" && : >>"$PEESO_MAINTENANCE/lock"; } ||
      echo "peesoML: $PEESO_MAINTENANCE can't be written, so \`maintenance flush\` won't work." >&2
    if [ "${PEESO_API:-}" = on ]; then
      cite=()
      case "${PEESO_API_SOURCE_LINE:-}" in
        "") ;;
        on | always | when-needed | off | never) cite=(--source-line "$PEESO_API_SOURCE_LINE") ;;
        *) echo "peesoML: PEESO_API_SOURCE_LINE is when-needed, always or never, not \"$PEESO_API_SOURCE_LINE\"; no source line is shown." >&2 ;;
      esac
      [ "${PEESO_MISSED:-}" = on ] && cite+=(--missed)
      # shellcheck disable=SC2046
      serve_api() { exec peeso-cli serve --api "${cite[@]}" $(flags) $(switches) $(days) --users /data/users --listen 0.0.0.0:8717; }
      if [ -n "$stale" ]; then
        serve_api &
        api=$!
        trap 'kill "$api" 2>/dev/null; wait "$api"; exit 0' TERM INT
        retry "$stale" &
        wait -n "$api" $! || true
        # The server ended on its own: end with it.
        kill -0 "$api" 2>/dev/null || { wait "$api"; exit; }
        echo "peesoML: restarting the API with the new dictionary."
        kill "$api"; wait "$api" || true
        trap - TERM INT
      fi
      serve_api
    fi
    [ -z "$stale" ] || retry "$stale" &
    exec sleep infinity ;;
  build-base) exec peeso-base.sh "${1:-core}" ;;
  chat)
    need_base; mkdir -p "$user_dir"
    # shellcheck disable=SC2046
    exec peeso-cli chat $(flags) $(switches) $(days) --online "$user_dir/online.hdc" --personal "$personal" "$@" ;;
  report) exec peeso-cli report "$@" --personal "$personal" --accounts /data/config/accounts.json ;;
  missed | alias) exec peeso-cli "$cmd" "$@" --personal "$personal" ;;
  think)
    case "${1:-}" in list | delete) exec peeso-cli think "$@" --personal "$personal" ;; esac
    need_base; mkdir -p "$user_dir"
    # shellcheck disable=SC2046
    exec peeso-cli think $(flags) $(switches) --online "$user_dir/online.hdc" --personal "$personal" "$@" ;;
  setup) mkdir -p "$user_dir"; exec peeso-cli setup "$@" --personal "$personal" "${accounts[@]}" ;;
  account | device) exec peeso-cli "$cmd" "$@" "${accounts[@]}" ;;
  memory) exec peeso-cli memory "$@" --personal "$personal" --online "$user_dir/online.hdc" ;;
  online) exec peeso-cli online "$@" --online "$user_dir/online.hdc" ;;
  fairness) exec peeso-cli fairness "$@" --personal "$personal" --reviewed /data/config/fairness.reviewed.tsv ;;
  watch)
    facts=$(ls "$root"/*/watch.hdc 2>/dev/null | head -1 || true)
    [ -n "$facts" ] || { echo "peesoML: no watch.hdc built yet (run build-base watch first)" >&2; exit 1; }
    exec peeso-cli watch "$@" --facts "$facts" ;;
  maintenance)
    if [ "${1:-}" = flush ]; then
      shift
      exec peeso-cli maintenance flush --for "${PEESO_BACKUP_PAUSE:-15m}" "$@" /data/users /data/config
    fi
    exec peeso-cli maintenance "$@" ;;
  audit) exec peeso-cli audit --updates /data/logs/updates.log --accounts /data/config/accounts.json --personal "$personal" "$@" ;;
  health) exec peeso-health.sh ;;
  version) echo "${PEESO_VERSION:-dev}" ;;
  flags) flags ;;
  *) exec peeso-cli "$cmd" "$@" ;;
esac
