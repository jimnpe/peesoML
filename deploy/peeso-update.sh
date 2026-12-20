#!/usr/bin/env bash
# peesoML updater for a home NAS. Run every 5 minutes (systemd timer or cron, see README.md).
#
#  1. Ask the registry (GHCR) for the newest X.Y.Z tag.
#  2. If it is newer than the running version: pull it, remember the running one as
#     "previous", and restart on the new one.
#  3. Wait for the container's health check. If it does not turn healthy, switch back to
#     "previous" by itself, and never try that version again.
#  4. Log every update and rollback to <data>/logs/updates.log (`peeso-cli audit` shows it).
#
# Settings come from the .env next to docker-compose.yml (see peeso.env.example).
# Usage: peeso-update.sh [--dir <folder with docker-compose.yml and .env>] [--check]
set -euo pipefail

dir=$(cd "$(dirname "$0")" && pwd)
check_only=0
while [ $# -gt 0 ]; do
  case "$1" in
    --dir) dir=$2; shift 2 ;;
    --check) check_only=1; shift ;;
    *) echo "usage: peeso-update.sh [--dir <compose folder>] [--check]" >&2; exit 2 ;;
  esac
done

# shellcheck source=peeso-lib.sh
. "$(dirname "$0")/peeso-lib.sh"
peeso_load "$dir"

exec 9>"$state/lock"
flock -n 9 || { echo "another update is running"; exit 0; }

if [ -f "$state/hold" ]; then
  echo "updates are on hold at $(cat "$state/hold") (manual rollback); peeso-rollback.sh --release resumes them"
  exit 0
fi

current=$(peeso_current)
tags=$(peeso_tags) || { echo "could not read tags from $PEESO_REGISTRY" >&2; exit 1; }
newest=$(tail -1 <<<"$tags")
# The newest version that has not failed its health check here before.
latest=$(grep -vxF -f "$state/bad-versions" <<<"$tags" 2>/dev/null | tail -1 || true)
[ -f "$state/bad-versions" ] || latest=$newest
if [ -z "$latest" ] || ! version_newer "$latest" "$current"; then
  skipped=""
  [ -n "$newest" ] && [ "$newest" != "$latest" ] && skipped="; skipping $newest, which failed its health check before"
  echo "up to date ($current; newest published: ${newest:-none}$skipped)"
  exit 0
fi
echo "new version: $current -> $latest"
[ "$check_only" = 1 ] && exit 0

if ! docker pull -q "$PEESO_IMAGE:$latest" >/dev/null; then
  log_event pull-failed "$current" "$latest" "docker pull failed"
  exit 1
fi

echo "$current" > "$state/previous"
started=$(date +%s)
peeso_switch "$latest"
if reason=$(peeso_wait_healthy); then
  log_event update "$current" "$latest" "healthy after $(( $(date +%s) - started )) s"
  exit 0
fi

# Unhealthy: go back to the version that was running.
echo "$latest" >> "$state/bad-versions"
peeso_switch "$current"
if back=$(peeso_wait_healthy); then
  log_event rollback "$latest" "$current" "$latest was not healthy: $reason"
else
  log_event rollback-failed "$latest" "$current" "$latest was not healthy: $reason; $current after rollback: $back"
  exit 1
fi
