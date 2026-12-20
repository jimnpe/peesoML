#!/usr/bin/env bash
# Rolls peesoML back by hand to a given version and holds automatic updates there until
# you release the hold.
#
#   peeso-rollback.sh <X.Y.Z>        switch to X.Y.Z (pulled if needed) and hold updates
#   peeso-rollback.sh --previous     switch to the version that ran before the last update
#   peeso-rollback.sh --release      resume automatic updates
#   [--dir <folder with docker-compose.yml and .env>] may come first
set -euo pipefail

dir=$(cd "$(dirname "$0")" && pwd)
if [ "${1:-}" = "--dir" ]; then dir=$2; shift 2; fi
target=${1:-}
[ -n "$target" ] || { echo "usage: peeso-rollback.sh [--dir <folder>] <X.Y.Z> | --previous | --release" >&2; exit 2; }

# shellcheck source=peeso-lib.sh
. "$(dirname "$0")/peeso-lib.sh"
peeso_load "$dir"
exec 9>"$state/lock"
flock -w 600 9 || { echo "an update is still running" >&2; exit 1; }

current=$(peeso_current)
case "$target" in
  --release)
    rm -f "$state/hold"
    log_event hold-released "$current" "$current" ""
    exit 0 ;;
  --previous)
    target=$(cat "$state/previous" 2>/dev/null) || { echo "no previous version recorded" >&2; exit 1; } ;;
esac
[[ "$target" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo "not a version: $target" >&2; exit 2; }

docker image inspect "$PEESO_IMAGE:$target" >/dev/null 2>&1 || docker pull -q "$PEESO_IMAGE:$target" >/dev/null
echo "$current" > "$state/previous"
peeso_switch "$target"
echo "$target" > "$state/hold"
if result=$(peeso_wait_healthy); then
  log_event manual-rollback "$current" "$target" "by hand, healthy; updates on hold (peeso-rollback.sh --release resumes them)"
else
  log_event rollback-failed "$current" "$target" "by hand: $result"
  exit 1
fi
