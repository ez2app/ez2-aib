#!/usr/bin/env bash
# aib-knives: os=unix
# P3 (6770f DESIGN-cleanlog-6770f-1128 r1 §三): the clean patrol's timer is six hours. The rest of
# the clean log's knives are knives-cleanlog-6770f.sh (one wrapper per file).
# Broken, it turns its test red and still builds under -D warnings. Run from the repo root.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# knife-anchors reads only $1..$9 of a function: one wrapper per file
tm() { python3 -I scripts/knife.py crates/aibd/src/timers.rs "$1" "$2" --expect-fail "disk_clean::tests::$3" \
  -- cargo test -p aibd --locked --lib "disk_clean::tests::$3"; }
# P3 the patrol every six minutes
tm '    secs(6 * 3600),' '    secs(6 * 60), // knife' the_patrol_asks_the_scan_and_touches_nothing
