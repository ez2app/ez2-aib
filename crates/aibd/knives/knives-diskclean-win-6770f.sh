#!/usr/bin/env bash
# aib-knives: os=windows
# aib-knives: job=rust-windows
# r4 N6 (6770f; f163c REVIEW-chain-r4-6770f-f163c-22299f0d): on Windows a drive written with `\\?\`
# is the same drive as without it, so a process path in either form keeps a folder in use.
# Broken, it turns its test red and still builds under -D warnings. Run from the repo root.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# knife-anchors reads only $1..$9 of a function: one wrapper per file
dw() { python3 -I scripts/knife.py crates/aibd/src/disk_clean.rs "$1" "$2" --expect-fail "disk_clean::tests::$3" \
  -- cargo test -p aibd --locked --lib "disk_clean::tests::$3"; }
# r4 N6 `\\?\C:` taken as another drive than `C:`
dw '            Prefix::VerbatimDisk(d) | Prefix::Disk(d) => {' '            Prefix::Disk(d) => {' a_verbatim_drive_path_is_in_the_same_folder
