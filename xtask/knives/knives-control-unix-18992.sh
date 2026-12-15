#!/usr/bin/env bash
# aib-knives: os=unix   # stop_group is Unix code; Windows ends the command's Job (aeb5c, afb95 12-13)
# aib-xtask knife-control, the one knife of knives-control-9ad07.sh whose code Windows does not build.
# Run from the repo root.
set -eo pipefail
umask 022
# DKC19 the command that was running is not ended
python3 -I scripts/knife.py crates/aib-sys/src/run_group.rs '            stop_group(pid);' \
  '            let _ = stop_group;' --expect-fail a_stop_puts_the_file_back_and_says_no_verdict \
  -- cargo test -p aib-xtask --locked --test control_stop
