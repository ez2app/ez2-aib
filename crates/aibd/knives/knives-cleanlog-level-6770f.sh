#!/usr/bin/env bash
# aib-knives: os=unix
# The scan's rows carry the level by the clean log's table (DECISION-cleanup-catalog r1 定案 3;
# fc7f9 IFACE-cleanlog-page-fc7f9-1128 §2), never a fixed one. Broken, it turns its test red and
# still builds under -D warnings. Run from the repo root.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# knife-anchors reads only $1..$9 of a function: one wrapper per file
lv() { python3 -I scripts/knife.py crates/aibd/src/disk_clean.rs "$1" "$2" --expect-fail "disk_clean_dev::tests::$3" \
  -- cargo test -p aibd --locked --lib "disk_clean_dev::tests::$3"; }
# a build cache shown as level 1 (pre-ticked as safe)
lv '            "level": aib_cleanlog::level_of(c.why)})' '            "level": aib_cleanlog::level_of("old_version")}) // knife' each_row_says_what_deleting_it_does
