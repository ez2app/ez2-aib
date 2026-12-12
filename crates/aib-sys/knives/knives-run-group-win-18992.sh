#!/usr/bin/env bash
# aib-knives: os=windows
# aib-knives: job=rust-windows
# RGW1 what a command that ended by itself left running in its Job is waited for (aeb5c 12-12 0f85f94c7d N2; the Unix
# half is ST8 of aib-knife's knives-stop-18992.sh). Run from the repo root.
set -eu
python3 -I scripts/knife.py crates/aib-sys/src/run_group.rs '        if let Some(code) = tree.try_exit()? {' \
  '        if let Some(code) = tree.try_exit()? { if code != 99 { break Some(code); }' \
  --expect-fail what_a_command_leaves_in_its_tree_is_ended_with_it -- cargo test -p aib-sys --locked --lib run_group::
