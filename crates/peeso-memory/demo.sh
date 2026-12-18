#!/usr/bin/env bash
# Two "sessions" against a throwaway memory folder, then the 20k-memory benchmark.
set -euo pipefail
cd "$(dirname "$0")/../.."
cargo build --release -q -p peeso-memory
DIR=$(mktemp -d)
M() { target/release/peeso-memory --dir "$DIR" "$@"; }
say() { printf '\n\033[1m%s\033[0m\n' "$*"; }

say "Session 1: the user mentions some facts"
M remember "Jim's dog is named Biscuit"
M remember "Jim's food allergy: peanuts"
M remember "Jim wants to visit Japan next autumn"
M remember "Jim's passport expires in October"
M consolidate

say "Session 2 (new process, nothing in RAM): ask about them"
rm -f "$DIR/hot.json"   # forget what was 'in mind' so the first ask has to go to disk
M recall "what's my dog called"
M recall "any food allergy"
M recall "what's my favourite football team"   # never told: no guess

say "Where everything lives"
M stats

say "Benchmark: 20,000 memories"
target/release/peeso-memory bench --n 20000
rm -rf "$DIR"
