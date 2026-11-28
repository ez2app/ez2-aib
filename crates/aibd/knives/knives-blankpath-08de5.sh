#!/usr/bin/env bash
# aib-knives: os=unix
# BP1 (tsp1 11-29, ebab8 00:04; 3e53b): a long letter's relay file in a folder with a blank is read
# whole (the path after 「請讀:」 to the end of its line). Each rule, broken, turns its own test red.
# Run from the repo root.
set -eo pipefail
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
bp() { python3 -I scripts/knife.py crates/aibd/src/dm_import.rs "$1" "$2" --expect-fail "dm_import::tests::$3" \
  -- cargo test -p aibd --locked --lib "dm_import::tests::$3"; }
# BP1 the path is cut at its first blank
bp '    let p = rest.lines().next()?.trim();' '    let p = rest.split_whitespace().next()?.trim(); // knife' a_relay_file_in_a_folder_with_a_blank_is_read_whole
echo "KNIVES-OK blankpath 1"
