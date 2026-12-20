#!/usr/bin/env bash
# Shared by peeso-update.sh and peeso-rollback.sh. Needs bash, docker (with compose), curl,
# flock, sed and sort -V: all on a stock NAS with Docker. No jq, no third-party updater.

# Reads <dir>/.env and sets the variables the scripts use.
peeso_load() {
  compose_dir=$1
  env_file="$compose_dir/.env"
  [ -f "$env_file" ] || { echo "no $env_file (copy peeso.env.example to .env)" >&2; exit 2; }
  set -a
  # shellcheck disable=SC1090
  . "$env_file"
  set +a
  : "${PEESO_IMAGE:=ghcr.io/jimnpe/peesoml}" "${PEESO_REGISTRY:=https://ghcr.io}"
  : "${PEESO_REPOSITORY:=jimnpe/peesoml}" "${PEESO_HEALTH_TIMEOUT:=240}" "${PEESO_CONTAINER:=peeso}"
  : "${PEESO_DATA_DIR:?set PEESO_DATA_DIR in .env}"
  state="$PEESO_DATA_DIR/updater"   # not mounted into the container
  updates_log="$PEESO_DATA_DIR/logs/updates.log"
  mkdir -p "$state" "$PEESO_DATA_DIR/logs"
}

# One tab-separated line per event: time, event, from, to, detail. Never personal data.
log_event() {
  local line
  line=$(printf '%s\t%s\t%s\t%s\t%s' "$(date -u +%Y-%m-%dT%H:%M:%SZ)" "$1" "$2" "$3" "${4//$'\t'/ }")
  [ -s "$updates_log" ] || printf '# time\tevent\tfrom\tto\tdetail\n' > "$updates_log"
  printf '%s\n' "$line" >> "$updates_log"
  printf '%s\n' "$line"
}

peeso_current() { sed -n 's/^PEESO_VERSION=//p' "$env_file" | tail -1; }

# true if $1 is a newer X.Y.Z than $2
version_newer() {
  [ "$1" != "$2" ] && [ "$(printf '%s\n%s\n' "$1" "$2" | sort -V | tail -1)" = "$1" ]
}

# GET a registry API URL, doing the standard Bearer-token dance when asked (GHCR always asks,
# even for public packages; GHCR_USER/GHCR_TOKEN are used for private ones).
registry_get() {
  local url=$1 headers realm service scope token creds=()
  headers=$(curl -sS -o /dev/null -D - "$url") || return 1
  if grep -qi '^HTTP/[0-9.]* 200' <<<"$headers"; then curl -fsS "$url"; return; fi
  local www
  www=$(grep -i '^www-authenticate:' <<<"$headers" | tr -d '\r') || return 1
  realm=$(sed -n 's/.*realm="\([^"]*\)".*/\1/p' <<<"$www")
  service=$(sed -n 's/.*service="\([^"]*\)".*/\1/p' <<<"$www")
  scope=$(sed -n 's/.*scope="\([^"]*\)".*/\1/p' <<<"$www")
  [ -n "$realm" ] || return 1
  [ -n "${GHCR_TOKEN:-}" ] && creds=(-u "${GHCR_USER:-token}:$GHCR_TOKEN")
  token=$(curl -fsS "${creds[@]}" -G "$realm" --data-urlencode "service=$service" --data-urlencode "scope=$scope" |
    sed -n 's/.*"token" *: *"\([^"]*\)".*/\1/p')
  [ -n "$token" ] || return 1
  curl -fsS -H "Authorization: Bearer $token" "$url"
}

# Every plain X.Y.Z tag, oldest first (no pre-releases, not "latest").
peeso_tags() {
  local body
  body=$(registry_get "$PEESO_REGISTRY/v2/$PEESO_REPOSITORY/tags/list?n=1000") || return 1
  { grep -o '"[0-9][0-9]*\.[0-9][0-9]*\.[0-9][0-9]*"' <<<"$body" || true; } | tr -d '"' | sort -uV
}

# Pins .env to version $1 and recreates the service on it.
peeso_switch() {
  local tmp="$env_file.tmp"
  sed "s/^PEESO_VERSION=.*/PEESO_VERSION=$1/" "$env_file" > "$tmp" && mv "$tmp" "$env_file"
  switched_to=$1
  # The variables from .env are exported in this shell and would override the file, so the
  # new version is passed explicitly.
  PEESO_VERSION=$1 docker compose --project-directory "$compose_dir" up -d peeso >"$state/compose.log" 2>&1 ||
    echo "docker compose up failed for $1: $(tail -1 "$state/compose.log")" >&2
}

# Waits for the health check. Prints the reason and returns 1 if it is not healthy in time.
peeso_wait_healthy() {
  local start deadline status out running
  start=$(date +%s); deadline=$(( start + PEESO_HEALTH_TIMEOUT ))
  while [ "$(date +%s)" -lt "$deadline" ]; do
    status=$(docker inspect -f '{{.State.Status}} {{if .State.Health}}{{.State.Health.Status}}{{else}}none{{end}}' "$PEESO_CONTAINER" 2>/dev/null || echo "missing missing")
    running=$(docker inspect -f '{{index .Config.Labels "org.opencontainers.image.version"}}' "$PEESO_CONTAINER" 2>/dev/null || true)
    if [ -n "${switched_to:-}" ] && [ "$running" != "$switched_to" ]; then
      status="running $running instead of $switched_to"; sleep 3; continue
    fi
    case "$status" in
      "running healthy") echo "healthy"; return 0 ;;
      *" unhealthy") break ;;
      exited*|dead*) break ;;
    esac
    sleep 3
  done
  out=$(docker inspect -f '{{if .State.Health}}{{range .State.Health.Log}}{{.Output}}{{"\n"}}{{end}}{{end}}' "$PEESO_CONTAINER" 2>/dev/null | sed '/^$/d' | tail -1 | cut -c1-300)
  echo "status \"${status:-unknown}\" after $(( $(date +%s) - start )) s${out:+; last health check: $out}"
  return 1
}
