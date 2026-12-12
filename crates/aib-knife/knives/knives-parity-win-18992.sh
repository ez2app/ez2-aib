#!/usr/bin/env bash
# aib-knives: os=windows
# aib-knives: job=rust-windows
# aib-knife --verify-parse in Git's bash: the stand-ins are what the knife file calls (aeb5c 12-13 knife-count r2 M1).
# Run from the repo root.
set -eu
# PW1 the machine's own python3 and cargo come before the stand-ins
python3 -I scripts/knife.py crates/aib-knife/src/parity.rs '                         PATH=\"$d:/usr/bin:$PATH\"\nexport PATH\n\' \
  '                         PATH=\"/usr/bin:$PATH\"\nexport PATH\n\' \
  --expect-fail a_control_is_compared_and_not_run -- cargo test -p aib-knife --locked --lib a_control_is_compared_and_not_run
