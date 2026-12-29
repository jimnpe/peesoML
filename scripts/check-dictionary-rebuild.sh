#!/usr/bin/env bash
# Checks in the built image that a Wiktionary dictionary built by an older version is built again
# by itself, and how its download is fetched and kept: a read-only container, no network, and a
# two-page dump given as a file. First the dump is missing, so the build fails and the old
# dictionary goes on answering; then it is there, the download that had broken off goes on, and the
# API restarts with the new dictionary. After a restart of the container nothing is built again. A
# kept download is used without the source, a wrong checksum is refused, and with
# PEESO_KEEP_WIKTIONARY=off nothing is kept.
#
# Usage: scripts/check-dictionary-rebuild.sh <image>
set -euo pipefail
image=$1
tmp=$(mktemp -d)
box=peeso-dictionary-check-$$
trap 'docker rm -f "$box" >/dev/null 2>&1 || true; sudo rm -rf "$tmp"' EXIT
fail() { echo "FAILED: $*" >&2; docker logs "$box" 2>&1 | tail -20 >&2; exit 1; }

mkdir -p "$tmp"/{base/v1/wiktionary,base/mirror,base/wiktionary_cache,users,config,logs}
printf '#credit\tEnglish Wiktionary (CC BY-SA 4.0)\nwug\tnoun\t0\ta small bird\n' >"$tmp/base/v1/wiktionary/wiktionary.dict"
echo "built by an older version" >"$tmp/base/v1/wiktionary/BUILT"
chmod -R a-w "$tmp/base/v1/wiktionary"
printf '<page>\n<title>WZCP</title>\n<ns>0</ns>\n<text>==English==\n===Proper noun===\n# {{initialism of|en|Wug Zorb Configuration Protocol}}\n</text>\n</page>\n' | bzip2 >"$tmp/dump"
dump=enwiktionary-20300101-pages-articles.xml.bz2
sha=$(sha1sum "$tmp/dump" | cut -d' ' -f1)
echo "$sha  $dump" >"$tmp/base/mirror/enwiktionary-latest-sha1sums.txt"
# A download that broke off after its first bytes.
head -c 20 "$tmp/dump" >"$tmp/base/wiktionary_cache/enwiktionary.xml.bz2.partial"
echo "$sha file:///data/base/mirror/$dump" >"$tmp/base/wiktionary_cache/wanted"
sudo chown -R 10001:10001 "$tmp"/{base,users,config,logs}

run=(--read-only --tmpfs /tmp --cap-drop ALL --security-opt no-new-privileges:true --network none
  -e PEESO_API=on -e PEESO_WIKTIONARY_URL=file:///data/base/mirror/enwiktionary-latest-pages-articles.xml.bz2
  -v "$tmp/base:/data/base" -v "$tmp/users:/data/users" -v "$tmp/config:/data/config" -v "$tmp/logs:/data/logs")
docker run -d --name "$box" "${run[@]}" "$image" >/dev/null
within() { local n=$1; shift; for _ in $(seq "$n"); do "$@" >/dev/null 2>&1 && return; sleep 1; done; return 1; }
in_box() { docker exec -i "$box" peeso-entrypoint.sh "$@"; }
chat() { in_box chat <<<"$1" 2>&1; }
api() { docker exec "$box" curl -sS --max-time 10 http://127.0.0.1:8717/v1/chat/completions -H "Authorization: Bearer $key" -H 'Content-Type: application/json' -d "{\"model\":\"peeso\",\"messages\":[{\"role\":\"user\",\"content\":\"$1\"}]}"; }
logged() { docker logs "$box" 2>&1 | grep -q "$1"; }

within 60 docker exec "$box" peeso-health.sh || fail "the container isn't healthy"
in_box setup --accept-adults-only >/dev/null
in_box account create check --confirm-18 >/dev/null
key=$(in_box account apikey create check | grep -oE 'peeso-[0-9a-f]{64}' | head -1)
[ -n "$key" ] || fail "no API key"

within 30 logged "wiktionary build stopped" || fail "the build didn't say that it failed"
[[ $(chat "what does wug mean?") == *"a small bird"* ]] || fail "the old dictionary stopped answering"
docker exec "$box" peeso-base.sh status | grep '^wiktionary: failed' || fail "status doesn't show the failed build"
within 30 api "what does wug mean?" || fail "the API isn't up"

sudo install -o 10001 -g 10001 -m 644 "$tmp/dump" "$tmp/base/mirror/$dump"
within 180 logged "restarting the API with the new dictionary" || fail "it wasn't built again by itself"
new="WZCP stands for Wug Zorb Configuration Protocol."
[[ $(chat "what is wzcp?") == *"$new"* ]] || fail "chat doesn't use the new dictionary: $(chat 'what is wzcp?')"
says_new() { [[ $(api "what is wzcp?") == *"$new"* ]]; }
within 30 says_new || fail "the API doesn't use the new dictionary: $(api 'what is wzcp?')"
docker exec "$box" peeso-base.sh status | grep '^wiktionary: built' || fail "status doesn't show the new build"
[ -z "$(docker exec "$box" peeso-base.sh stale)" ] || fail "the new dictionary still counts as old"

docker restart -t 5 "$box" >/dev/null
within 60 docker exec "$box" peeso-health.sh || fail "unhealthy after a restart"
[ "$(docker logs "$box" 2>&1 | grep -c 'building it again in the background')" = 1 ] || fail "it was built again after a restart"
echo "an old Wiktionary dictionary was built again by itself"

kept() { docker exec "$box" sh -c 'ls /data/base/wiktionary_cache'; }
[[ $(kept) == *enwiktionary.xml.bz2.sha1* ]] || fail "the download wasn't kept: $(kept)"
# Another base format builds it again: from what was kept, with the source gone.
sudo rm -rf "$tmp/base/mirror"
docker exec -e PEESO_BASE_FORMAT=2 "$box" peeso-base.sh wiktionary || fail "the kept download wasn't used"
docker exec -e PEESO_BASE_FORMAT=3 -e PEESO_KEEP_WIKTIONARY=off "$box" peeso-base.sh wiktionary || fail "a build that keeps nothing"
[ -z "$(kept)" ] || fail "something was kept: $(kept)"
# A download that doesn't match its checksum isn't used.
sudo install -d -o 10001 -g 10001 "$tmp/base/mirror"
sudo install -o 10001 -g 10001 -m 644 "$tmp/dump" "$tmp/base/mirror/$dump"
echo "0000000000000000000000000000000000000000  $dump" | sudo tee "$tmp/base/mirror/enwiktionary-latest-sha1sums.txt" >/dev/null
out=$(docker exec -e PEESO_BASE_FORMAT=4 "$box" peeso-base.sh wiktionary 2>&1) && fail "a wrong checksum was accepted"
[[ $out == *"doesn't match its checksum"* ]] || fail "a wrong checksum: $out"
echo "the download is kept, checked and used again"
