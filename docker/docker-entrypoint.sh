#!/usr/bin/env bash
set -euo pipefail

if [ "$#" -gt 0 ]; then
  case "$1" in
    compile-base|compile-lod|run)
      exec peeso-cli "$@"
      ;;
  esac
fi

ARGS=(
  run
  --base "${PEESO_BASE:-/app/base/common_sense.hdc}"
  --personal "${PEESO_PERSONAL:-/data/personal.hdc}"
  --seed "${PEESO_SEED:-/app/data/common_sense_seed.toml}"
)

if [ -n "${PEESO_LOD:-}" ] && [ -f "${PEESO_LOD}" ]; then
  ARGS+=(--lod "${PEESO_LOD}")
fi

if [ "${PEESO_TRACE:-0}" = "1" ]; then
  ARGS+=(--trace)
fi

exec peeso-cli "${ARGS[@]}" "$@"
