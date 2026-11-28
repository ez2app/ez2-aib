#!/usr/bin/env bash
# aib-knives: os=windows
# aib-knives: job=rust-windows
# CT4 (f163c REVIEW-cleanlog-r3-6770f-f163c-e6b1abea L1): on Windows the risks are in a read-only
# box that scrolls, so a long list is never cut off under the typing field. Broken, it turns its
# test red and still builds under -D warnings. Run from the repo root.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# knife-anchors reads only $1..$9 of a function: one wrapper per file
tw() { python3 -I scripts/knife.py crates/aib-sys/src/typed.rs "$1" "$2" --expect-fail "typed::tests::$3" \
  -- cargo test -p aib-sys --locked --lib "typed::tests::$3"; }
# CT4 the risks' box has no scroll bar (a fourth item cut off)
tw '        WS_BORDER | WS_VSCROLL | WS_TABSTOP | (ES_MULTILINE | ES_READONLY | ES_AUTOVSCROLL) as u32' '        WS_BORDER | WS_VSCROLL.min(0) | WS_TABSTOP | (ES_MULTILINE | ES_READONLY | ES_AUTOVSCROLL) as u32 // knife (keeps WS_VSCROLL used: -D warnings, ebab8 andywin n=55)' the_risks_box_scrolls_and_is_read_only
