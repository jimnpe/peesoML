#!/usr/bin/env bash
# Runs the 20 EVAL_QUESTIONS word for word in two sessions (a fresh personal store; session 2
# is a new process, for #12's recall). Extra arguments are passed to `peeso-cli chat`.
set -euo pipefail
bin=${PEESO:-target/release/peeso-cli}
dir=$(mktemp -d)
s1=("hi" "what is a cat?" "where do fish live?" "what is a microwave used for?" "is fire hot?"
  "why does my wifi drop when the microwave is on?" "where did you learn that?"
  "my computer is running slow, what could cause that?" "what does rain cause?"
  "what's the opposite of hot?" "who is the mayor of my town?"
  "remember that my server backup runs on Sunday nights.")
s2=("when does my backup run?" "ugh, my server won't boot and I'm so frustrated"
  "what do a fish and a boat have in common?" "if I unplug the router, what stops working?"
  "explain why ice floats, in simple words" "my cat keeps knocking things off the table, why?"
  "what have you gotten curious about lately?"
  "Here's a made-up word: \"the glorp hid under the bed because the vacuum was loud.\" What is a glorp probably like?"
  "My Wi-Fi drops every evening around 6, and my TV buffers then too. What's going on, and what should I try first?")
echo "=== session s1"
printf '%s\n' "${s1[@]}" exit | "$bin" chat --echo --personal "$dir/personal.hdc" "$@"
echo "=== session s2"
printf '%s\n' "${s2[@]}" exit | "$bin" chat --echo --personal "$dir/personal.hdc" "$@"
rm -rf "$dir"
