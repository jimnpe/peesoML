#!/usr/bin/env bash
# Checks in the built image that `peeso-base.sh world` works the way it runs at home: a read-only
# container, its normal working directory and user, and a cache that is already complete. There is
# no network, so anything that would download again fails. Then the container restarts and is
# asked something only world.almanac knows. Also: a step that fails fails the whole build, and
# `status` names the file that was missing.
#
# Usage: scripts/check-world-build.sh <image>
set -euo pipefail
image=$1
tmp=$(mktemp -d)
box=peeso-world-check-$$
trap 'docker rm -f "$box" >/dev/null 2>&1 || true; sudo rm -rf "$tmp"' EXIT
fail() { echo "FAILED: $*" >&2; exit 1; }

mkdir -p "$tmp"/{base,users,config,logs}
mapfile -t ask < <(cargo run -q -p wikidata --example world_cache -- "$tmp/base/world_cache")
sudo chown -R 10001:10001 "$tmp"/{base,users,config,logs}
before=$(sudo sh -c "cd '$tmp/base/world_cache' && find . -type f | sort | xargs sha256sum | sha256sum")

run=(--read-only --tmpfs /tmp --cap-drop ALL --security-opt no-new-privileges:true --network none
  -v "$tmp/base:/data/base" -v "$tmp/users:/data/users" -v "$tmp/config:/data/config" -v "$tmp/logs:/data/logs")
docker run -d --name "$box" "${run[@]}" "$image" >/dev/null
ready() { for _ in $(seq 60); do docker exec "$box" peeso-health.sh >/dev/null 2>&1 && return; sleep 1; done; docker logs "$box"; fail "the container isn't healthy"; }
question() { docker exec -i "$box" peeso-entrypoint.sh chat <<<"${ask[0]}" 2>&1; }

ready
[[ $(question) != *"${ask[1]}"* ]] || fail "it knew the answer before the build"
timeout 120 docker exec "$box" peeso-base.sh world || { docker exec "$box" peeso-base.sh status; fail "the world build"; }
docker exec "$box" peeso-base.sh status | grep '^world: built' || fail "status doesn't show the world build"
after=$(sudo sh -c "cd '$tmp/base/world_cache' && find . -type f | sort | xargs sha256sum | sha256sum")
[ "$before" = "$after" ] || fail "the cache was changed"
docker restart -t 2 "$box" >/dev/null
ready
said=$(question)
[[ $said == *"${ask[1]}"* ]] || fail "after a restart, \"${ask[0]}\" got: $said"
echo "after a restart: ${ask[0]} ${ask[1]}"

# The first of several steps fails, for a file that isn't there: the others may not hide it.
broken=(-e PEESO_BASE_FORMAT=2 -e PEESO_SHARE=/tmp/share)
out=$(docker run --rm "${run[@]}" "${broken[@]}" --entrypoint sh "$image" -c '
  cp -r /opt/peeso/share /tmp/share && rm /tmp/share/lod_bootstrap/lod-data.json
  peeso-base.sh core 2>/dev/null && echo "built all the same"
  peeso-base.sh status')
[[ $out == "core: failed"*"/tmp/share/lod_bootstrap/lod-data.json"* ]] || fail "a missing file: $out"
echo "$out"
