#!/usr/bin/env bash
# Runs the release binaries on an emulated baseline CPU (no AVX/AVX2) to prove they don't
# need anything beyond the portable target. x86_64: QEMU's Nehalem model (= x86-64-v2:
# SSE4.2 + POPCNT, no AVX). aarch64 (when cross-built): QEMU's plain Cortex-A53 (ARMv8.0).
#
# Usage: scripts/check-baseline-cpu.sh [target-dir]    (needs qemu-user: apt install qemu-user)
set -euo pipefail
dir="${1:-target/release}"
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT

case "$(file -b "$dir/wonder")" in
  *x86-64*)  run=(qemu-x86_64 -cpu Nehalem) ;;
  *aarch64*) run=(qemu-aarch64 -cpu cortex-a53) ;;
  *) echo "unknown binary architecture"; exit 1 ;;
esac

# The baseline path must be the one taken, and the hot loops must run on it.
"${run[@]}" "$dir/peeso-cli" --help >/dev/null 2>&1 || true   # must not die on a signal
printf '%s\t%s\t%s\t%s\t%s\n' \
  '/a/[/r/Causes/,/c/en/spark/,/c/en/fire/]' /r/Causes /c/en/spark /c/en/fire '{"weight": 2.0}' \
  '/a/[/r/Causes/,/c/en/fire/,/c/en/smoke/]' /r/Causes /c/en/fire /c/en/smoke '{"weight": 2.0}' \
  '/a/[/r/AtLocation/,/c/en/fish/,/c/en/sea/]' /r/AtLocation /c/en/fish /c/en/sea '{"weight": 1.0}' \
  > "$tmp/mini.csv"
gzip -c "$tmp/mini.csv" > "$tmp/mini.csv.gz"
"${run[@]}" "$dir/peeso-cli" compile-conceptnet --input "$tmp/mini.csv.gz" --out "$tmp/cn.hdc"
out="$("${run[@]}" "$dir/wonder" why smoke --concepts "$tmp/cn.hdc")"
echo "$out"
grep -q "fire" <<<"$out"
echo "baseline CPU check passed (${run[*]})"
