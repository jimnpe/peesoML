# peesoML container image

`docker/Dockerfile` builds `ghcr.io/jimnpe/peesoml`. Releases build and push it automatically
(`.github/workflows/release.yml`).

```bash
# Both architectures, as CI does (cross-compiled, no emulation needed)
docker buildx build -f docker/Dockerfile --platform linux/amd64,linux/arm64 --build-arg VERSION=0.0.0-dev .
# One architecture, loaded locally
docker buildx build -f docker/Dockerfile --load --build-arg VERSION=0.0.0-dev -t peesoml:dev .
```

- **Multi-stage.** A Rust builder on the build machine's own platform cross-compiles
  `peeso-cli` and `wonder` for the target (`x86-64-v2` for amd64, generic for arm64, from
  `.cargo/config.toml`; faster paths are picked at runtime; never `target-cpu=native`). The
  runtime is `debian:trixie-slim` with `smartmontools`, `ca-certificates`, `curl`, `unzip` and
  `tini`, running as uid 10001 (`peeso`).
- **No knowledge or personal data in the image.** Volumes: `/data/base` (built on first run,
  read-only after), `/data/users` (personal layers, on encrypted storage), `/data/config`,
  `/data/logs`.
- **Entrypoint** (`peeso-entrypoint.sh`): `serve` (default), `build-base core|conceptnet|wiktionary|wikidata|world|watch|status` (`status` also lists what is unfinished or failed, with how far it got and its last error),
  `chat`, `account …`, `memory …`, `online log`, `alias …`, `watch drives`, `maintenance …`, `audit`, `health`, `version`; anything else goes to
  `peeso-cli`.
- **People, places, dates and counts from Wikidata** are a switch in the compose file. `on` fetches
  them in the background at the first start (about 1.5 hours, one query every 5 s; a stopped
  fetch tries again by itself after a minute, then twice as long each time up to an hour, and goes on
  where it was); `off` leaves them out of the answers. Without the switch they are
  used once `build-base world` has been run. The API uses them after a restart.
  Up to version 0.8.0 this build always failed after the fetch ("No such file or directory"); 0.8.1 and later
  finishes it from what was fetched (`base/world_cache`), without fetching again.

  ```yaml
  services:
    peeso:
      environment:
        PEESO_WORLD: "on"   # or "off"
  ```
- **The Wiktionary download is kept** in `base/wiktionary_cache`, about 1.7 GB, so that building the dictionary
  again needs no download. It is not part of a backup, as it can be fetched again. `PEESO_KEEP_WIKTIONARY: "off"`
  deletes it after each build. A download that breaks off goes on where it stopped, and a finished one is used only
  if it matches Wikimedia's checksum. To get a newer Wiktionary, delete the folder and `base/v1/wiktionary`.
- **A Wiktionary dictionary built by an older version** is built again by itself after an update, in the
  background. The old one answers until the new one is ready, then the API restarts for a moment. An install from
  before the download was kept downloads it once more. `peeso-base.sh status` shows a build that failed; it is tried
  again, waiting longer each time.
- **Looking things up** is off. `PEESO_SEARCH: "ask"` makes chat and the API say "I don't know the answer to
  this. Would you like me to look up X?", naming what it would look up, and a yes (or "can you find out?") looks the thing up on Wikipedia and ArchWiki;
  `"always"` looks it up without asking. Only the name of the thing asked about is sent.
  `PEESO_THINK: "on"` keeps what it couldn't answer for `peeso-entrypoint.sh think`, which you run from a
  nightly job; the answer comes at the start of a later conversation.
- **Reports of bad replies** ("report this" in a chat) are kept for 30 days in `users/<account>/reports`;
  `PEESO_REPORT_DAYS: "90"` changes that. Read them with
  `docker exec -it -e PEESO_USER=alex peeso peeso-entrypoint.sh report list` (or `show <id>`), which asks for alex's API key.
- **Questions the API can't answer** are not kept. `PEESO_MISSED: "on"` keeps them, for `peeso-entrypoint.sh missed list`.
- **The API for chat apps** is off unless `PEESO_API` is `on` in [`compose.yaml`](compose.yaml).
  It then answers on port 8717 of the Docker network. The published port is commented out: a chat
  app on the same network doesn't need it, and Docker's port forwarding can hide who is calling,
  so publish it on one home address only. `build-base` of a new source needs a restart before
  the API uses it.

  ```bash
  docker exec -it peeso peeso-entrypoint.sh setup --accept-adults-only
  docker exec -it peeso peeso-entrypoint.sh account create alex --confirm-18
  docker exec -it peeso peeso-entrypoint.sh account apikey create alex   # shown once
  docker exec -it -e PEESO_USER=alex peeso peeso-entrypoint.sh memory list
  ```
  `PEESO_API_SOURCE_LINE` says when a reply ends with "Source: …": `when-needed` (the fact was read online, the answer
  is unsure, or sources disagree), `always` or `never`, the default. `on` and `off` still work, as `always` and `never`.
  [`deploy/librechat`](../deploy/librechat/README.md) is a complete setup with a chat page.
- **Backups:** `docker exec peeso peeso-entrypoint.sh maintenance flush` prints an id and pauses writes to `users` and
  `config`; `… maintenance resume <id>` ends the pause, and fails if it was over before (15 minutes, or
  `PEESO_BACKUP_PAUSE`, or `flush --for 45m`). See [Backups](../README.md#backups) for a script and the restore.
- **Health check** (`peeso-health.sh`): asks a real question ("what is a firewall used for?")
  with a throwaway personal store and expects an answer.
- **Labels:** `org.opencontainers.image.source`, `.version`, `.revision`, `.licenses=AGPL-3.0`.
- `smartctl` has the `cap_sys_rawio` file capability, so `watch drives` works as uid 10001 in
  a container given `--cap-add SYS_RAWIO` and read-only device access; without that capability
  smartctl refuses to start ("operation not permitted"), which is the intended default.
