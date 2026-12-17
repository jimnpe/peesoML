# peesoML Docker Image & Container Info

## Build Image
From the repository root:
```bash
docker build -f docker/Dockerfile -t peesoml:latest .
```
The multi-stage build compiles `peeso-cli` in `--release` mode (portable `-C target-cpu=x86-64-v2` via `.cargo/config.toml`) and pre-compiles:
- `/app/base/common_sense.hdc` (from `data/common_sense_seed.toml`)
- `/app/base/lod_base.hdc` + `/app/base/lod_base.hdc.lang` (from `lod_bootstrap/`)

## Run Interactive REPL
```bash
docker compose -f docker/docker-compose.yml run --rm peesoml
```
Or directly with `docker run`:
```bash
docker run --rm -it \
  --cap-add=IPC_LOCK --ulimit memlock=-1:-1 \
  -v peeso_personal:/data \
  peesoml:latest --trace
```

## Runtime Architecture & Container Requirements
- **Hot Tier (80 KiB `mlock`):** `snn-kernel` pins the 64-slot `HotRingBuffer` with `libc::mlock`. Grant `--cap-add=IPC_LOCK` and `--ulimit memlock=-1:-1` (included in `docker-compose.yml`) for OS memory pinning; falls back cleanly without panicking if restricted.
- **Warm Tier (`/data/personal.hdc`):** Persistent volume mount storing user STDP feedback (`1` = LTP, `0` = LTD).
- **Cold Tier (`/app/base/*.hdc`):** Immutable 4 KB-aligned `ReadOnlyBase` binary images mapped zero-copy with `mmap` + `MADV_WILLNEED`.
- **Non-Root Execution:** Runs as `peeso` (UID `10001`).

## Subcommand Overrides
Pass any `peeso-cli` subcommand (`compile-base`, `compile-lod`, `run`) to override the default REPL:
```bash
docker run --rm -v "$(pwd)":/work peesoml:latest \
  compile-lod --catalog /work/lod-data.json --rdf-dir /work/rdf --out /work/lod.hdc
```
