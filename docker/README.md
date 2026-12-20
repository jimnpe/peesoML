# peesoML container image

`docker/Dockerfile` builds `ghcr.io/jimnpe/peesoml`. Releases build and push it automatically
(`.github/workflows/release.yml`); to run it on a NAS, see [deploy/README.md](../deploy/README.md).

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
- **Entrypoint** (`peeso-entrypoint.sh`): `serve` (default), `build-base core|conceptnet|wikidata|watch|status`,
  `chat`, `memory …`, `watch drives`, `audit`, `health`, `version`; anything else goes to
  `peeso-cli`.
- **Health check** (`peeso-health.sh`): asks a real question ("what is a firewall used for?")
  with a throwaway personal store and expects an answer.
- **Labels:** `org.opencontainers.image.source`, `.version`, `.revision`, `.licenses=AGPL-3.0`.
- `smartctl` has the `cap_sys_rawio` file capability, so `watch drives` works as uid 10001 in
  a container given `--cap-add SYS_RAWIO` and read-only device access; without that capability
  smartctl refuses to start ("operation not permitted"), which is the intended default.
