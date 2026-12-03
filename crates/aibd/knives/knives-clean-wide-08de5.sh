#!/usr/bin/env bash
# aib-knives: os=unix
# CW1–CW3 (08de5 12-02; ebab8 05:42): ez2_host::clean keeps what a custom domain's lines need —
# the comma between dns_names (two names must not glue into one bogus name), the capitals of
# a base64url verify_txt_value, a domain line longer than 80. Each, broken, turns its test red.
# Run from the repo root.
set -eo pipefail
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# knife-anchors reads only $1..$9 of a function: one wrapper per file and test target
cw() { python3 -I scripts/knife.py crates/aibd/src/ez2_host.rs "$1" "$2" --expect-fail only_the_three_read_only_actions_reach_the_gate \
  -- cargo test -p aibd --locked --lib ez2_host::tests::only_the_three_read_only_actions_reach_the_gate; }
# CW1 the comma is dropped: own.example,www.own.example becomes own.examplewww.own.example
cw "                        || matches!(c, ' ' | '.' | ':' | '_' | '-' | ',')" \
   "                        || matches!(c, ' ' | '.' | ':' | '_' | '-') // knife"
# CW2 a TXT value loses its capitals (the owner would copy a value that never matches)
cw '            let named = ["name ", "operation ", "verify_txt_value "]' \
   '            let named = ["name ", "operation ", "verify_txt_valuex "] // knife'
# CW3 domain lines cut at 80 like every other line
cw '                .take(if wide { 1100 } else { 80 })' \
   '                .take(if wide { 80 } else { 80 }) // knife'
echo KNIVES-OK
