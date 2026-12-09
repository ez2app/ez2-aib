#!/usr/bin/env bash
# aib-knives: os=macos   # the test has a cfg!(target_os = "macos") branch, so on ubuntu a knife missed (a_codex_work_seat_writes_its_own_folder_only; run 48252237082)
# WC1 (08de5 12-01; #909 seat_codex 500): the closed read list is added to a claude work seat
# only, as the trusted list; a codex work seat has no sandbox settings and must still open.
# Broken, its test turns red. Run from the repo root.
set -eo pipefail
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# knife-anchors reads only $1..$9 of a function: one wrapper per file and test target
wc() { python3 -I scripts/knife.py crates/aibd/src/seats.rs "$1" "$2" --expect-fail "$3" \
  -- cargo test -p aibd --locked --test seat_codex "$3"; }
# WC1 every brand's work seat needs the closed list in its sandbox settings
wc '    if aib_seatopen::sandboxed(&req.mode, cfg!(unix)) && req.provider == "claude" {' \
   '    if aib_seatopen::sandboxed(&req.mode, cfg!(unix)) && (req.provider == "claude" || !req.provider.is_empty()) { // knife' \
   a_codex_work_seat_writes_its_own_folder_only
echo "KNIVES-OK work-deny-claude 1"
