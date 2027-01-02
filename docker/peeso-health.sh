#!/usr/bin/env bash
# Health check: asks a real question and expects a real answer. It uses a throwaway personal
# store in /tmp, so it never reads or writes anyone's personal memory.
set -uo pipefail
question=${PEESO_HEALTH_QUESTION:-what is a firewall used for?}
expect=${PEESO_HEALTH_EXPECT:-used for}
tmp=$(mktemp -d /tmp/peeso-health.XXXXXX) || exit 1
trap 'rm -rf "$tmp"' EXIT
# shellcheck disable=SC2046
# Its own store is no part of a backup, so a pause doesn't concern it.
answer=$(printf '%s\n' "$question" | PEESO_MAINTENANCE='' timeout 25 peeso-cli chat $(peeso-entrypoint.sh flags) --personal "$tmp/personal.hdc" 2>"$tmp/err")
status=$?
if [ $status -ne 0 ]; then echo "unhealthy: chat exited $status: $(tail -1 "$tmp/err")"; exit 1; fi
if ! grep -qi -- "$expect" <<<"$answer" || grep -qi "don't know" <<<"$answer"; then
  echo "unhealthy: no answer to \"$question\" (got: $(tr '\n' ' ' <<<"$answer" | cut -c1-200))"; exit 1
fi
echo "healthy: $(grep -i -- "$expect" <<<"$answer" | head -1 | cut -c1-200)"
