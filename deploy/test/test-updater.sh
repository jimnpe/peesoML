#!/usr/bin/env bash
# End-to-end test of peeso-update.sh and peeso-rollback.sh against a local registry, with
# three versions of one image: 0.0.1 and 0.0.2 healthy, 0.0.3 deliberately unhealthy (its
# answer templates are removed, so the health check's question gets no answer).
#
#   deploy/test/test-updater.sh <healthy image>      e.g. peesoml:ci
#
# Needs docker with compose. Uses localhost:5000 and a scratch folder; cleans up after itself.
set -euo pipefail

src=${1:?usage: test-updater.sh <healthy image>}
here=$(cd "$(dirname "$0")/.." && pwd)
work=$(mktemp -d /tmp/peeso-updater-test.XXXXXX)
reg=localhost:5000
project=peesoupdatertest
fail() { echo "FAIL: $*" >&2; exit 1; }
cleanup() {
  docker compose --project-directory "$work/deploy" -p "$project" down -v --remove-orphans >/dev/null 2>&1 || true
  docker rm -f peeso-test-registry >/dev/null 2>&1 || true
  rm -rf "$work"
}
trap cleanup EXIT

docker run -d --rm --name peeso-test-registry -p 5000:5000 registry:3 >/dev/null
for _ in $(seq 30); do curl -fsS "http://$reg/v2/" >/dev/null 2>&1 && break; sleep 1; done

# Same binaries, different version labels; 0.0.3 is broken on purpose.
publish() {
  local v=$1 extra=${2:-}
  printf 'FROM %s\nLABEL org.opencontainers.image.version=%s\nENV PEESO_VERSION=%s\n%s\n' "$src" "$v" "$v" "$extra" |
    docker build -q -t "$reg/peesoml:$v" - >/dev/null
  docker push -q "$reg/peesoml:$v" >/dev/null
}
publish 0.0.1
publish 0.0.2
broken=$'USER root\nRUN rm /opt/peeso/share/data/answer.lang\nUSER peeso'

# A deploy folder like the one on the NAS.
mkdir -p "$work/deploy" "$work/data" "$work/users"
cp "$here"/docker-compose.yml "$here"/peeso-*.sh "$work/deploy/"
cat > "$work/deploy/.env" <<EOF
COMPOSE_PROJECT_NAME=$project
PEESO_IMAGE=$reg/peesoml
PEESO_VERSION=0.0.1
PEESO_DATA_DIR=$work/data
PEESO_USERS_DIR=$work/users
PEESO_REGISTRY=http://$reg
PEESO_REPOSITORY=peesoml
PEESO_HEALTH_TIMEOUT=150
PEESO_HEALTH_INTERVAL=5s
PEESO_HEALTH_START=5s
EOF
mkdir -p "$work/data/base" "$work/data/config" "$work/data/logs"
chown -R 10001:10001 "$work/data/base" "$work/data/config" "$work/users" 2>/dev/null || chmod -R 0777 "$work/data" "$work/users"
up="$work/deploy/peeso-update.sh --dir $work/deploy"
rollback="$work/deploy/peeso-rollback.sh --dir $work/deploy"
version() { sed -n 's/^PEESO_VERSION=//p' "$work/deploy/.env"; }
running() { docker inspect -f '{{index .Config.Labels "org.opencontainers.image.version"}}' peeso; }

echo "== start on 0.0.1"
docker compose --project-directory "$work/deploy" up -d peeso >/dev/null
. "$here/peeso-lib.sh"; peeso_load "$work/deploy"
peeso_wait_healthy >/dev/null || fail "0.0.1 did not start healthy"
[ "$(running)" = 0.0.1 ] || fail "running $(running), expected 0.0.1"

echo "== 0.0.2 published: update"
$up
[ "$(version)" = 0.0.2 ] && [ "$(running)" = 0.0.2 ] || fail "expected 0.0.2 after update, have $(version)/$(running)"
grep -q $'\tupdate\t0.0.1\t0.0.2\t' "$work/data/logs/updates.log" || fail "update not logged"

echo "== 0.0.3 (unhealthy) published: automatic rollback"
publish 0.0.3 "$broken"
$up || true
[ "$(version)" = 0.0.2 ] && [ "$(running)" = 0.0.2 ] || fail "expected rollback to 0.0.2, have $(version)/$(running)"
grep -q $'\trollback\t0.0.3\t0.0.2\t' "$work/data/logs/updates.log" || fail "rollback not logged"
grep -qx 0.0.3 "$work/data/updater/bad-versions" || fail "0.0.3 not marked bad"
docker inspect -f '{{.State.Health.Status}}' peeso | grep -qx healthy || fail "not healthy after rollback"

echo "== next run does not retry 0.0.3"
out=$($up)
grep -q "skipping 0.0.3" <<<"$out" || fail "retried the bad version: $out"

echo "== manual rollback to 0.0.1 holds updates"
$rollback 0.0.1
[ "$(running)" = 0.0.1 ] || fail "manual rollback did not run 0.0.1"
out=$($up)
grep -q "on hold" <<<"$out" || fail "updater did not respect the hold: $out"

echo "== release the hold: back to the newest good version"
$rollback --release
$up
[ "$(running)" = 0.0.2 ] || fail "expected 0.0.2 after the hold was released, have $(running)"

echo "== peeso-cli audit shows every event"
audit=$(docker exec peeso peeso-entrypoint.sh audit)
echo "$audit"
for want in "updated 0.0.1 -> 0.0.2" "ROLLED BACK 0.0.3 -> 0.0.2" "rolled back by hand 0.0.2 -> 0.0.1" "automatic updates resumed" "updated 0.0.1 -> 0.0.2"; do
  grep -qF "$want" <<<"$audit" || fail "audit is missing: $want"
done
echo "PASS: update, automatic rollback, no retry of a bad version, manual rollback + hold, audit"
